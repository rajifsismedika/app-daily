//! Filling the leave form in the spreadsheet editor: prefill an xlsx, hand it to OnlyOffice, and read
//! the cells back into a draft. The signing PDF is still rendered from the clean template by
//! `leave_document`, so nothing done in the editor can move the signature boxes.

use std::io::{Cursor, Read, Write};
use std::path::PathBuf;

use calamine::{Data, Reader, Xlsx};
use laravel::model::{create, update};
use laravel::time::ToSpan;
use laravel::time::civil::{Date, date};
use laravel::validation::InvalidInput;
use laravel::{Error, Result};
use serde_json::{Value, json};

use crate::actions::leave::{self, HandoverRow, LeaveFields, ProfileFields, handover_rows, profile_for};
use crate::actions::leave_document::{
    Cells, DEPARTMENT, GENDER, LEAVE_TYPE, OFFICE, POSITION, PTK_FIRST_ROW, PTK_ROWS, fill_xlsx, long_date,
    merge_due_dates, set_cells, short_date, storage_dir, template_path, utf8,
};
use crate::config::services::OnlyOffice;
use crate::integration::onlyoffice;
use crate::models::employee_profile::{DEPARTMENTS, POSITIONS, department_label, position_label};
use crate::models::leave_request::DRAFT;
use crate::models::{LeaveRequest, LeaveSheet, User};

const FORM_SHEET: &str = "Form Cuti SIM";
const PTK_SHEET: &str = "FORM PTK";

const FORM_INPUTS: [&str; 14] = [
    "G8", "O8", "O9", "G10", "O10", "G11", "O11", "G12", "G22", "G26", "G27", "G28", "G31", "G35",
];
const PTK_INPUTS: [&str; 3] = ["O8", "O10", "O12"];

pub fn configured(config: &OnlyOffice) -> bool {
    onlyoffice::credentials(config).is_some()
}

fn secret(config: &OnlyOffice) -> Result<&str> {
    onlyoffice::credentials(config)
        .map(|(_, secret)| secret)
        .ok_or_else(|| Error::msg("OnlyOffice belum dikonfigurasi"))
}

fn file_of(sheet_id: i64) -> PathBuf {
    storage_dir().join("sheets").join(format!("{sheet_id}.xlsx"))
}

pub fn file_path(sheet: &LeaveSheet) -> String {
    file_of(sheet.id).to_string_lossy().into_owned()
}

fn key_of(sheet: &LeaveSheet) -> String {
    format!(
        "leave-{}-{}-{}",
        sheet.id,
        sheet.created_at.as_second(),
        sheet.file_version
    )
}

/// A new editable form for `user`, prefilled from the profile or from an existing draft.
pub async fn open(user: &User, leave: Option<LeaveRequest>) -> Result<LeaveSheet> {
    let employee_id = user.id as i64;
    let cells = prefill(user, leave.as_ref()).await?;
    let template = tokio::fs::read(template_path()?).await.map_err(io)?;
    let derived = derived_cells(employee_id, leave.as_ref()).await?;
    let xlsx = editable(&fill_xlsx(&template, &derived)?, &cells)?;

    let supervisor_email = match &leave {
        Some(leave) => leave.supervisor_email.clone(),
        None => leave::default_supervisor(employee_id).await?.unwrap_or_default().1,
    };
    let sheet = create!(LeaveSheet {
        employee_id,
        leave_request_id: leave.as_ref().map(|l| l.id),
        replacement_email: leave.map(|l| l.replacement_email).unwrap_or_default(),
        supervisor_email,
        file_version: 1,
        revision: 0,
        error: None::<String>,
    })
    .await?;

    let path = file_of(sheet.id);
    if let Some(dir) = path.parent() {
        tokio::fs::create_dir_all(dir).await.map_err(io)?;
    }
    tokio::fs::write(path, xlsx).await.map_err(io)?;
    Ok(sheet)
}

fn io(error: std::io::Error) -> Error {
    Error::msg(format!("Lembar cuti gagal diproses: {error}"))
}

/// Cells the form derives from the profile and the dates. Shown locked; refreshed on the next open.
async fn derived_cells(employee_id: i64, leave: Option<&LeaveRequest>) -> Result<Cells> {
    let mut cells = Cells::default();
    if let Some(p) = profile_for(employee_id).await? {
        cells.handover_form = vec![
            ("G8".into(), p.full_name),
            ("G10".into(), department_label(&p.department_code).into()),
            ("G12".into(), position_label(&p.position_code).into()),
        ];
    }
    if let Some(l) = leave {
        cells.leave_form.push(("M26".into(), l.total_days.to_string()));
        cells.handover_form.push(("G14".into(), long_date(l.start_date)));
        cells.handover_form.push(("G16".into(), long_date(l.return_date)));
    }
    Ok(cells)
}

/// Every input cell of both sheets, filled or empty.
async fn prefill(user: &User, leave: Option<&LeaveRequest>) -> Result<Cells> {
    let employee_id = user.id as i64;
    let profile = profile_for(employee_id).await?;
    let mut form: Vec<(String, String)> = FORM_INPUTS.iter().map(|c| (c.to_string(), String::new())).collect();
    for (_, cell) in GENDER
        .iter()
        .chain(&OFFICE)
        .chain(&DEPARTMENT)
        .chain(&POSITION)
        .chain(&LEAVE_TYPE)
    {
        form.push((cell.to_string(), String::new()));
    }
    let mut ptk: Vec<(String, String)> = PTK_INPUTS.iter().map(|c| (c.to_string(), String::new())).collect();
    for row in PTK_FIRST_ROW..PTK_FIRST_ROW + PTK_ROWS {
        ptk.push((format!("C{row}"), String::new()));
        ptk.push((format!("N{row}"), String::new()));
    }

    let mut set_form = |cell: &str, value: String| {
        if let Some(entry) = form.iter_mut().find(|(c, _)| c == cell) {
            entry.1 = value;
        }
    };
    let tick = |code: &str, table: &[(&str, &str)], set: &mut dyn FnMut(&str, String)| {
        if let Some((_, cell)) = table.iter().find(|(c, _)| *c == code) {
            set(cell, "v".to_string());
        }
    };
    match &profile {
        Some(p) => {
            set_form("G8", p.full_name.clone());
            set_form("O8", p.nip.clone());
            set_form("O9", p.office_phone.clone().unwrap_or_default());
            set_form("G10", p.birth_place.clone());
            set_form("O10", p.phone.clone());
            set_form("G11", short_date(p.birth_date));
            set_form("O11", p.office_email.clone());
            set_form("G12", p.address.clone());
            tick(&p.gender, &GENDER, &mut set_form);
            tick(&p.department_code, &DEPARTMENT, &mut set_form);
            tick(&p.position_code, &POSITION, &mut set_form);
        }
        None => {
            set_form("G8", user.name.clone());
            set_form("O11", user.email.clone());
        }
    }

    match leave {
        Some(l) => {
            set_form("G22", l.supervisor_name.clone());
            set_form("G26", long_date(l.start_date));
            set_form("G27", long_date(l.end_date));
            set_form("G28", long_date(l.return_date));
            let notes = match (l.leave_type.as_str(), l.leave_type_other.as_deref()) {
                ("other", Some(other)) => format!("({other}) {}", l.notes),
                _ => l.notes.clone(),
            };
            set_form("G31", notes);
            set_form("G35", l.destination.clone());
            tick(&l.office_location, &OFFICE, &mut set_form);
            tick(&l.leave_type, &LEAVE_TYPE, &mut set_form);

            let label = |table: &[(&str, &str)], code: &str| {
                table
                    .iter()
                    .find(|(c, _)| *c == code)
                    .map_or("", |(_, l)| l)
                    .to_string()
            };
            let mut values = vec![
                ("O8".to_string(), l.replacement_name.clone()),
                ("O10".to_string(), label(&DEPARTMENTS, &l.replacement_department_code)),
                ("O12".to_string(), label(&POSITIONS, &l.replacement_position_code)),
            ];
            for (i, row) in handover_rows(l.id).await?.into_iter().take(PTK_ROWS).enumerate() {
                values.push((format!("C{}", PTK_FIRST_ROW + i), row.description));
                values.push((format!("N{}", PTK_FIRST_ROW + i), long_date(row.due_date)));
            }
            for (cell, value) in values {
                if let Some(entry) = ptk.iter_mut().find(|(c, _)| *c == cell) {
                    entry.1 = value;
                }
            }
        }
        None => {
            set_form(
                "G22",
                leave::default_supervisor(employee_id).await?.unwrap_or_default().0,
            );
            tick("head_office", &OFFICE, &mut set_form);
            tick("annual", &LEAVE_TYPE, &mut set_form);
        }
    }

    Ok(Cells {
        leave_form: form,
        handover_form: ptk,
        name_boxes: Vec::new(),
    })
}

/// Write the input cells and protect everything else.
pub fn editable(xlsx: &[u8], cells: &Cells) -> Result<Vec<u8>> {
    let zip_error = |e: &dyn std::fmt::Display| Error::msg(format!("Lembar cuti gagal diproses: {e}"));
    let mut zin = zip::ZipArchive::new(Cursor::new(xlsx)).map_err(|e| zip_error(&e))?;
    let mut parts: Vec<(String, Vec<u8>)> = Vec::new();
    for i in 0..zin.len() {
        let mut file = zin.by_index(i).map_err(|e| zip_error(&e))?;
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes).map_err(io)?;
        parts.push((file.name().to_string(), bytes));
    }

    let mut styles = parts
        .iter()
        .find(|(name, _)| name == "xl/styles.xml")
        .map(|(_, bytes)| utf8(bytes))
        .ok_or_else(|| Error::msg("Template tanpa styles.xml"))??;

    let mut zout = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    // styles.xml goes last: unlocking the cells appends to it.
    for (name, bytes) in parts.into_iter().filter(|(name, _)| name != "xl/styles.xml") {
        let bytes = match name.as_str() {
            "xl/worksheets/sheet1.xml" => protect(&utf8(&bytes)?, &cells.leave_form, &mut styles)?.into_bytes(),
            "xl/worksheets/sheet2.xml" => {
                let merged = merge_due_dates(&utf8(&bytes)?, &cells.handover_form);
                protect(&merged, &cells.handover_form, &mut styles)?.into_bytes()
            }
            "xl/workbook.xml" => utf8(&bytes)?
                .replacen("<sheets>", "<workbookProtection lockStructure=\"1\"/><sheets>", 1)
                .into_bytes(),
            _ => bytes,
        };
        zout.start_file(name, options).map_err(|e| zip_error(&e))?;
        zout.write_all(&bytes).map_err(io)?;
    }
    zout.start_file("xl/styles.xml", options).map_err(|e| zip_error(&e))?;
    zout.write_all(styles.as_bytes()).map_err(io)?;
    Ok(zout.finish().map_err(|e| zip_error(&e))?.into_inner())
}

fn protect(sheet: &str, values: &[(String, String)], styles: &mut String) -> Result<String> {
    let mut xml = set_cells(sheet, values)?;
    let mut unlocked: Vec<(usize, usize)> = Vec::new();
    for (cell, _) in values {
        let open = format!("<c r=\"{cell}\"");
        let Some(start) = xml.find(&open) else { continue };
        let Some(end) = xml[start..].find('>').map(|at| start + at) else {
            continue;
        };
        let tag = &xml[start..end];
        let (old, span) = match tag.find(" s=\"") {
            Some(at) => {
                let from = start + at + 4;
                let to = from + xml[from..end].find('"').unwrap_or(0);
                (xml[from..to].parse().unwrap_or(0), Some((from, to)))
            }
            None => (0, None),
        };
        let new = match unlocked.iter().find(|(from, _)| *from == old) {
            Some((_, new)) => *new,
            None => {
                let new = unlock_style(styles, old)?;
                unlocked.push((old, new));
                new
            }
        };
        match span {
            Some((from, to)) => xml.replace_range(from..to, &new.to_string()),
            None => xml.insert_str(start + open.len(), &format!(" s=\"{new}\"")),
        }
    }
    Ok(xml.replacen(
        "</sheetData>",
        "</sheetData><sheetProtection sheet=\"1\" objects=\"1\" scenarios=\"1\"/>",
        1,
    ))
}

/// Append an unlocked, text-formatted copy of cell style `index` and return its index. Text format keeps
/// a phone's leading zero and stops the editor from turning typed dates into serial numbers.
fn unlock_style(styles: &mut String, index: usize) -> Result<usize> {
    let bad = || Error::msg("Gaya sel template tidak terbaca");
    let open = styles.find("<cellXfs").ok_or_else(bad)?;
    let body = open + styles[open..].find('>').ok_or_else(bad)? + 1;
    let close = styles.find("</cellXfs>").ok_or_else(bad)?;

    let mut entries = Vec::new();
    let mut rest = &styles[body..close];
    while let Some(start) = rest.find("<xf ") {
        let head_end = start + rest[start..].find('>').ok_or_else(bad)?;
        let end = if rest.as_bytes()[head_end - 1] == b'/' {
            head_end + 1
        } else {
            head_end + rest[head_end..].find("</xf>").ok_or_else(bad)? + 5
        };
        entries.push(&rest[start..end]);
        rest = &rest[end..];
    }
    let source = entries.get(index).ok_or_else(bad)?;
    let count = entries.len();

    let head_end = source.find('>').ok_or_else(bad)?;
    let mut head = source[..head_end].trim_end_matches('/').to_string();
    for attribute in ["numFmtId", "applyNumberFormat", "applyProtection"] {
        if let Some(at) = head.find(&format!(" {attribute}=\"")) {
            let value = at + attribute.len() + 3;
            let end = value + head[value..].find('"').ok_or_else(bad)? + 1;
            head.replace_range(at..end, "");
        }
    }
    let inner = source[head_end + 1..].trim_end_matches("</xf>");
    let inner = match inner.find("<protection") {
        Some(at) => &inner[..at],
        None => inner,
    };
    let clone = format!(
        "{head} numFmtId=\"49\" applyNumberFormat=\"1\" applyProtection=\"1\">{inner}<protection locked=\"0\"/></xf>"
    );
    styles.insert_str(close, &clone);
    if let Some(at) = styles[open..body].find("count=\"") {
        let from = open + at + 7;
        let to = from + styles[from..].find('"').ok_or_else(bad)?;
        styles.replace_range(from..to, &(count + 1).to_string());
    }
    Ok(count)
}

/// Editor settings for the page, signed so the document server accepts them.
pub fn editor_config(config: &OnlyOffice, sheet: &LeaveSheet, user: &User) -> Result<Value> {
    let secret = secret(config)?;
    let base = &config.app_url;
    let base = format!(
        "{}/api/v1/onlyoffice/leave-sheets/{}",
        base.trim_end_matches('/'),
        sheet.id
    );
    let exp = chrono::Utc::now().timestamp() + 24 * 3600;
    let token = onlyoffice::sign(secret, &json!({ "sheet": sheet.id, "exp": exp }))?;
    let mut editor = json!({
        "documentType": "cell",
        "document": {
            "fileType": "xlsx",
            "key": key_of(sheet),
            "title": "Form Cuti.xlsx",
            "url": format!("{base}/file?token={token}"),
            "permissions": { "download": false, "print": false, "protect": false },
        },
        "editorConfig": {
            "callbackUrl": format!("{base}/callback?token={token}"),
            "lang": "id",
            "user": { "id": user.id.to_string(), "name": user.name },
            "customization": { "forcesave": false, "autosave": true },
        },
    });
    editor["token"] = json!(onlyoffice::sign(secret, &editor)?);
    Ok(editor)
}

/// Is `token` one we issued for this sheet?
pub fn owns_token(config: &OnlyOffice, sheet_id: i64, token: &str) -> bool {
    secret(config)
        .ok()
        .and_then(|s| onlyoffice::verify(s, token))
        .is_some_and(|claims| claims["sheet"].as_i64() == Some(sheet_id))
}

/// "Simpan": remember the two addresses the form has no cell for, then ask the editor for its content.
/// The result shows up as a higher `revision`, now or when the callback arrives.
pub async fn request_save(
    config: &OnlyOffice,
    mut sheet: LeaveSheet,
    replacement_email: String,
    supervisor_email: String,
) -> Result<()> {
    update! { sheet { replacement_email, supervisor_email, error: None::<String> } }.await?;
    if !onlyoffice::force_save(config, &key_of(&sheet)).await? {
        apply(sheet).await?;
    }
    Ok(())
}

/// Callback from the document server. Status 6 is our "save now", 2 is "editor closed, file changed".
pub async fn receive(config: &OnlyOffice, mut sheet: LeaveSheet, bearer: Option<&str>, body: &Value) -> Result<bool> {
    let secret = secret(config)?;
    // Trust only signed content: the header token wraps the body in `payload`, a body token is the body.
    let signed = bearer
        .and_then(|t| onlyoffice::verify(secret, t))
        .map(|claims| claims["payload"].clone())
        .or_else(|| body["token"].as_str().and_then(|t| onlyoffice::verify(secret, t)));
    let Some(event) = signed else { return Ok(false) };

    let status = event["status"].as_i64().unwrap_or_default();
    if status != 2 && status != 6 {
        return Ok(true);
    }
    let file_url = event["url"]
        .as_str()
        .ok_or_else(|| Error::msg("Callback tanpa alamat file"))?;
    let bytes = onlyoffice::download(config, file_url).await?;
    tokio::fs::write(file_of(sheet.id), bytes).await.map_err(io)?;

    if status == 6 {
        apply(sheet).await?;
    } else {
        let next = sheet.file_version + 1;
        update! { sheet { file_version: next } }.await?;
    }
    Ok(true)
}

/// Read the stored file into the profile and the draft. Rejections are recorded on the sheet.
async fn apply(mut sheet: LeaveSheet) -> Result<()> {
    let bytes = tokio::fs::read(file_of(sheet.id)).await.map_err(io)?;
    let outcome = match read(&bytes) {
        Ok(values) => save(&sheet, &values).await,
        Err(error) => Err(error),
    };
    let next = sheet.revision + 1;
    match outcome {
        Ok(id) => {
            update! { sheet { leave_request_id: Some(id), revision: next, error: None::<String> } }.await?;
        }
        Err(error) => {
            let message = explain(&error);
            update! { sheet { revision: next, error: Some(message) } }.await?;
        }
    }
    Ok(())
}

async fn save(sheet: &LeaveSheet, values: &SheetValues) -> Result<i64> {
    let existing = match sheet.leave_request_id {
        Some(id) => LeaveRequest::find(id).await?,
        None => None,
    };
    if existing.as_ref().is_some_and(|l| l.status != DRAFT) {
        return Err(InvalidInput::new()
            .with("status", "Pengajuan ini sudah dikonfirmasi, tidak bisa diubah lagi.")
            .into());
    }
    let (profile, fields) = parse(values, &sheet.replacement_email, &sheet.supervisor_email)?;
    leave::save_profile(sheet.employee_id, profile).await?;
    let saved = match existing {
        Some(leave) => leave::update_draft(leave, fields).await?,
        None => leave::create_draft(sheet.employee_id, fields).await?,
    };
    Ok(saved.id)
}

/// Field name -> where the user finds it on the form.
fn place(field: &str) -> String {
    let name = match field {
        "full_name" => "Nama (G8)",
        "nip" => "NIP (O8)",
        "birth_place" => "Tempat lahir (G10)",
        "birth_date" => "Tanggal lahir (G11)",
        "address" => "Alamat (G12)",
        "phone" => "No. HP (O10)",
        "office_email" => "Email kantor (O11)",
        "gender" => "Jenis kelamin (centang baris 9)",
        "department_code" => "Departemen (centang baris 14-16)",
        "position_code" => "Jabatan (centang baris 18 & 20)",
        "office_location" => "Lokasi kerja (centang N3/N5)",
        "leave_type" | "leave_type_other" => "Keperluan cuti (baris 29)",
        "start_date" => "Tanggal mulai (G26)",
        "end_date" => "Tanggal selesai (G27)",
        "return_date" => "Tanggal masuk (G28)",
        "notes" => "Keterangan (G31)",
        "destination" => "Alamat yang dituju (G35)",
        "supervisor_name" => "Nama atasan (G22)",
        "supervisor_email" => "Email atasan",
        "replacement_name" => "Nama pengganti (PTK O8)",
        "replacement_email" => "Email pengganti",
        "replacement_department_code" => "Departemen pengganti (PTK O10)",
        "replacement_position_code" => "Jabatan pengganti (PTK O12)",
        "status" => return String::new(),
        other => {
            if let Some(row) = other
                .strip_prefix("handover_tasks.")
                .and_then(|rest| rest.split('.').next())
                .and_then(|n| n.parse::<usize>().ok())
            {
                return format!("Uraian tugas ke-{}", row + 1);
            }
            "Form PTK"
        }
    };
    name.to_string()
}

fn explain(error: &Error) -> String {
    let Some(invalid) = error.downcast_ref::<InvalidInput>() else {
        return error.to_string();
    };
    invalid
        .errors()
        .iter()
        .map(|(field, messages)| {
            let message = messages.first().map(String::as_str).unwrap_or_default();
            match place(field) {
                place if place.is_empty() => message.to_string(),
                place => format!("{place}: {message}"),
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Trimmed text of the input cells.
#[derive(Debug, Default)]
pub struct SheetValues {
    pub form: std::collections::HashMap<String, String>,
    pub ptk: std::collections::HashMap<String, String>,
}

pub fn read(xlsx: &[u8]) -> Result<SheetValues> {
    let bad = |e: calamine::XlsxError| Error::msg(format!("File Excel tidak terbaca: {e}"));
    let mut book: Xlsx<_> = Xlsx::new(Cursor::new(xlsx)).map_err(bad)?;
    let mut values = SheetValues::default();

    let form = book.worksheet_range(FORM_SHEET).map_err(bad)?;
    let ticks = GENDER
        .iter()
        .chain(&OFFICE)
        .chain(&DEPARTMENT)
        .chain(&POSITION)
        .chain(&LEAVE_TYPE);
    for cell in FORM_INPUTS.iter().copied().chain(ticks.map(|(_, cell)| *cell)) {
        let text = position(cell).and_then(|at| form.get_value(at)).map(text_of);
        values.form.insert(cell.to_string(), text.unwrap_or_default());
    }

    let ptk = book.worksheet_range(PTK_SHEET).map_err(bad)?;
    let rows = (PTK_FIRST_ROW..PTK_FIRST_ROW + PTK_ROWS).flat_map(|r| [format!("C{r}"), format!("N{r}")]);
    for cell in PTK_INPUTS.iter().map(|c| c.to_string()).chain(rows) {
        let text = position(&cell).and_then(|at| ptk.get_value(at)).map(text_of);
        values.ptk.insert(cell, text.unwrap_or_default());
    }
    Ok(values)
}

/// "G8" -> zero-based (row, column). Single-letter columns cover the form.
fn position(cell: &str) -> Option<(u32, u32)> {
    let column = u32::from(cell.bytes().next()?.checked_sub(b'A')?);
    Some((cell.get(1..)?.parse::<u32>().ok()?.checked_sub(1)?, column))
}

fn text_of(data: &Data) -> String {
    match data {
        Data::Empty => String::new(),
        // A date cell pasted over the text format arrives as Excel's day serial.
        Data::DateTime(value) => excel_date(value.as_f64()).map(short_date).unwrap_or_default(),
        other => other.to_string().trim().to_string(),
    }
}

fn excel_date(serial: f64) -> Option<Date> {
    date(1899, 12, 30).checked_add((serial as i64).days()).ok()
}

/// "4 Januari 2027", "04/01/2027", "4-1-2027" or "2027-01-04".
pub fn parse_date(text: &str) -> Option<Date> {
    const MONTHS: [&str; 12] = [
        "jan", "feb", "mar", "apr", "mei", "jun", "jul", "agu", "sep", "okt", "nov", "des",
    ];
    let parts: Vec<&str> = text.split(['/', '-', ' ', '.']).filter(|p| !p.is_empty()).collect();
    let [a, b, c] = parts[..] else { return None };
    let month = match b.parse::<i8>() {
        Ok(n) => n,
        Err(_) => {
            let b = b.to_lowercase();
            MONTHS.iter().position(|m| b.starts_with(m))? as i8 + 1
        }
    };
    let (year, day) = if a.len() == 4 { (a, c) } else { (c, a) };
    if year.len() != 4 {
        return None;
    }
    Date::new(year.parse().ok()?, month, day.parse().ok()?).ok()
}

pub fn parse(
    values: &SheetValues,
    replacement_email: &str,
    supervisor_email: &str,
) -> Result<(ProfileFields, LeaveFields)> {
    let form = |cell: &str| values.form.get(cell).cloned().unwrap_or_default();
    let ptk = |cell: &str| values.ptk.get(cell).cloned().unwrap_or_default();
    let mut errors = InvalidInput::new();

    let mut ticked = |field: &str, table: &[(&str, &str)]| {
        let codes: Vec<&str> = table
            .iter()
            .filter(|(_, cell)| !form(cell).is_empty())
            .map(|(code, _)| *code)
            .collect();
        match codes[..] {
            [code] => code.to_string(),
            [] => {
                errors.add(field, "Belum ada yang dicentang");
                String::new()
            }
            _ => {
                errors.add(field, "Centang satu saja");
                String::new()
            }
        }
    };
    let gender = ticked("gender", &GENDER);
    let office_location = ticked("office_location", &OFFICE);
    let department_code = ticked("department_code", &DEPARTMENT);
    let position_code = ticked("position_code", &POSITION);
    let leave_type = ticked("leave_type", &LEAVE_TYPE);

    let mut required_date = |field: &str, text: String| {
        parse_date(&text).unwrap_or_else(|| {
            errors.add(field, "Tulis tanggal seperti 4 Januari 2027");
            date(2000, 1, 1)
        })
    };
    let birth_date = required_date("birth_date", form("G11"));
    let start_date = required_date("start_date", form("G26"));
    let end_date = required_date("end_date", form("G27"));
    let return_date = match form("G28") {
        text if text.is_empty() => None,
        text => Some(required_date("return_date", text)),
    };

    let mut code_of = |field: &str, text: String, table: &[(&str, &str)]| {
        let found = table.iter().find(|(_, label)| label.eq_ignore_ascii_case(&text));
        found.map(|(code, _)| code.to_string()).unwrap_or_else(|| {
            let choices: Vec<&str> = table.iter().map(|(_, label)| *label).collect();
            errors.add(field, format!("Isi salah satu: {}", choices.join(", ")));
            String::new()
        })
    };
    let replacement_department_code = code_of("replacement_department_code", ptk("O10"), &DEPARTMENTS);
    let replacement_position_code = code_of("replacement_position_code", ptk("O12"), &POSITIONS);

    let mut handover = Vec::new();
    for row in PTK_FIRST_ROW..PTK_FIRST_ROW + PTK_ROWS {
        let (description, due) = (ptk(&format!("C{row}")), ptk(&format!("N{row}")));
        if description.is_empty() && due.is_empty() {
            continue;
        }
        match parse_date(&due) {
            Some(due_date) => handover.push(HandoverRow { description, due_date }),
            None => {
                errors.add(
                    format!("handover_tasks.{}.due_date", handover.len()),
                    format!("Jatuh tempo baris {row} belum berupa tanggal"),
                );
            }
        }
    }

    if !errors.is_empty() {
        return Err(errors.into());
    }

    // "Yang Lain" has no cell of its own: "(jenis) keterangan".
    let notes = form("G31");
    let other = notes
        .strip_prefix('(')
        .and_then(|rest| rest.split_once(')'))
        .filter(|_| leave_type == "other");
    let (leave_type_other, notes) = match other {
        Some((kind, rest)) => (Some(kind.trim().to_string()), rest.trim().to_string()),
        None => (None, notes.clone()),
    };

    let profile = ProfileFields {
        full_name: form("G8"),
        gender,
        nip: form("O8"),
        birth_place: form("G10"),
        birth_date,
        address: form("G12"),
        phone: form("O10"),
        office_phone: Some(form("O9")),
        office_email: form("O11"),
        department_code,
        position_code,
    };
    let fields = LeaveFields {
        leave_type,
        leave_type_other,
        start_date,
        end_date,
        return_date,
        total_days: None,
        replacement_name: ptk("O8"),
        replacement_email: replacement_email.trim().to_string(),
        replacement_department_code,
        replacement_position_code,
        office_location,
        supervisor_name: form("G22"),
        supervisor_email: supervisor_email.trim().to_string(),
        notes,
        destination: form("G35"),
        leave_phone: form("O10"),
        handover,
    };
    Ok((profile, fields))
}
