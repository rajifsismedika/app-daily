//! Leave form PDF: fill `Form Cuti.xlsx` (sheets "Form Cuti SIM" + "FORM PTK") and convert with LibreOffice.
//!
//! The template is patched at XML level, not through a spreadsheet library, because the signature
//! frames and the logo are drawings that spreadsheet libraries drop on save.
//! Env: `LEAVE_TEMPLATE_PATH` (the xlsx, kept out of git), `LEAVE_STORAGE_DIR` (default `storage/leave`).

use crate::models::employee_profile::{department_label, position_label};
use crate::models::{EmployeeProfile, LeaveHandoverTask, LeaveRequest};
use laravel::time::civil::Date;
use laravel::{Error, Result};
use std::io::{Cursor, Read, Write};
use std::path::{Path, PathBuf};

pub struct DocumentData {
    pub profile: EmployeeProfile,
    pub leave: LeaveRequest,
    pub handover: Vec<LeaveHandoverTask>,
}

/// Values to write: `(cell, text)` per sheet, and `((col, row), text)` for the text boxes in the drawing
/// (0-based anchor position of the signature name boxes).
#[derive(Default, Debug)]
pub struct Cells {
    pub leave_form: Vec<(String, String)>,
    pub handover_form: Vec<(String, String)>,
    pub name_boxes: Vec<((u32, u32), String)>,
}

const MONTHS: [&str; 12] = [
    "Januari",
    "Februari",
    "Maret",
    "April",
    "Mei",
    "Juni",
    "Juli",
    "Agustus",
    "September",
    "Oktober",
    "November",
    "Desember",
];

/// Checkbox cells ("v" goes in the box left of the label).
const GENDER: [(&str, &str); 2] = [("male", "G9"), ("female", "I9")];
const OFFICE: [(&str, &str); 2] = [("head_office", "N3"), ("site", "N5")];
const DEPARTMENT: [(&str, &str); 12] = [
    ("management", "G14"),
    ("hrd", "G15"),
    ("finance_accounting", "G16"),
    ("it_dev", "I14"),
    ("it_product", "I15"),
    ("it_ops_support", "I16"),
    ("it_innovation_dev", "L14"),
    ("business_marketing", "L15"),
    ("software_dev", "L16"),
    ("mobile_apps", "N14"),
    ("design", "N15"),
    ("it_hospital_core", "N16"),
];
const POSITION: [(&str, &str); 8] = [
    ("ceo", "G18"),
    ("cto", "I18"),
    ("spv_coordinator", "L18"),
    ("senior_staff", "N18"),
    ("coo", "G20"),
    ("head_of_division", "I20"),
    ("leader", "L20"),
    ("staff", "N20"),
];
const LEAVE_TYPE: [(&str, &str); 5] = [
    ("annual", "G29"),
    ("maternity", "I29"),
    ("marriage", "L29"),
    ("sick", "N29"),
    ("other", "P29"),
];

/// "21 Desember 2026"
pub fn long_date(date: Date) -> String {
    format!("{} {} {}", date.day(), MONTHS[date.month() as usize - 1], date.year())
}

fn short_date(date: Date) -> String {
    format!("{:02}/{:02}/{}", date.day(), date.month(), date.year())
}

fn tick(code: &str, table: &[(&str, &str)], out: &mut Vec<(String, String)>) {
    if let Some((_, cell)) = table.iter().find(|(c, _)| *c == code) {
        out.push((cell.to_string(), "v".to_string()));
    }
}

/// First PTK row / last PTK row of the "Uraian pekerjaan" table.
const PTK_FIRST_ROW: usize = 22;
const PTK_ROWS: usize = 15;

pub fn cells(data: &DocumentData) -> Cells {
    let (p, l) = (&data.profile, &data.leave);
    let mut f: Vec<(String, String)> = Vec::new();
    let mut put = |cell: &str, text: String| f.push((cell.to_string(), text));

    put("G8", p.full_name.clone());
    put("O8", p.nip.clone());
    put(
        "O9",
        p.office_phone
            .clone()
            .filter(|v| !v.trim().is_empty())
            .unwrap_or_else(|| "-".into()),
    );
    put("G10", p.birth_place.clone());
    put("O10", p.phone.clone());
    put("G11", short_date(p.birth_date));
    put("O11", p.office_email.clone());
    put("G12", p.address.clone());
    put("G22", l.supervisor_name.clone());
    put("G26", long_date(l.start_date));
    put("M26", l.total_days.to_string());
    put("G27", long_date(l.end_date));
    put("G28", long_date(l.return_date));
    let notes = match (l.leave_type.as_str(), l.leave_type_other.as_deref()) {
        ("other", Some(other)) => format!("({other}) {}", l.notes),
        _ => l.notes.clone(),
    };
    put("G31", notes);
    put("G35", l.destination.clone());

    tick(&p.gender, &GENDER, &mut f);
    tick(&l.office_location, &OFFICE, &mut f);
    tick(&p.department_code, &DEPARTMENT, &mut f);
    tick(&p.position_code, &POSITION, &mut f);
    tick(&l.leave_type, &LEAVE_TYPE, &mut f);

    let mut h: Vec<(String, String)> = vec![
        ("G8".into(), p.full_name.clone()),
        ("O8".into(), l.replacement_name.clone()),
        ("G10".into(), department_label(&p.department_code).into()),
        ("O10".into(), department_label(&l.replacement_department_code).into()),
        ("G12".into(), position_label(&p.position_code).into()),
        ("O12".into(), position_label(&l.replacement_position_code).into()),
        ("G14".into(), long_date(l.start_date)),
        ("G16".into(), long_date(l.return_date)),
        ("C44".into(), p.full_name.clone()),
        ("G44".into(), l.replacement_name.clone()),
    ];
    for (i, row) in data.handover.iter().take(PTK_ROWS).enumerate() {
        h.push((format!("C{}", PTK_FIRST_ROW + i), row.description.clone()));
        h.push((format!("N{}", PTK_FIRST_ROW + i), long_date(row.due_date)));
    }

    Cells {
        leave_form: f,
        handover_form: h,
        // Atasan Langsung box, Pemohon Cuti box.
        name_boxes: vec![((2, 56), l.supervisor_name.clone()), ((7, 56), p.full_name.clone())],
    }
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// Write `text` into `cell` as an inline string, keeping the cell's style.
fn set_cell(xml: &str, cell: &str, text: &str) -> Result<String> {
    let open = format!("<c r=\"{cell}\"");
    let missing = || Error::msg(format!("Sel {cell} tidak ada di template"));
    let start = xml.find(&open).ok_or_else(missing)?;
    let gt = start + xml[start..].find('>').ok_or_else(missing)?;
    let self_closing = xml.as_bytes()[gt - 1] == b'/';
    let (attrs_end, end) = if self_closing {
        (gt - 1, gt + 1)
    } else {
        (gt, gt + xml[gt..].find("</c>").ok_or_else(missing)? + 4)
    };

    let mut attrs = xml[start + open.len()..attrs_end].to_string();
    if let Some(t) = attrs.find(" t=\"") {
        let close = attrs[t + 4..].find('"').map_or(attrs.len(), |i| t + 4 + i + 1);
        attrs.replace_range(t..close, "");
    }
    let new = format!(
        "<c r=\"{cell}\"{attrs} t=\"inlineStr\"><is><t xml:space=\"preserve\">{}</t></is></c>",
        escape(text)
    );
    Ok(format!("{}{}{}", &xml[..start], new, &xml[end..]))
}

fn set_cells(xml: &str, values: &[(String, String)]) -> Result<String> {
    values
        .iter()
        .try_fold(xml.to_string(), |xml, (cell, text)| set_cell(&xml, cell, text))
}

fn number_after(segment: &str, tag: &str) -> Option<u32> {
    let rest = &segment[segment.find(tag)? + tag.len()..];
    rest[..rest.find('<')?].parse().ok()
}

/// Fill the empty text box anchored at (col, row) with `text`.
fn set_name_boxes(xml: &str, boxes: &[((u32, u32), String)]) -> String {
    const ANCHOR: &str = "<xdr:oneCellAnchor>";
    xml.split_inclusive("</xdr:oneCellAnchor>")
        .map(|segment| {
            if !segment.contains(ANCHOR) {
                return segment.to_string();
            }
            let key = (number_after(segment, "<xdr:col>"), number_after(segment, "<xdr:row>"));
            let text = boxes
                .iter()
                .find(|((c, r), _)| key == (Some(*c), Some(*r)))
                .map(|(_, t)| t);
            match text {
                Some(text) => {
                    let run = format!("<a:r><a:rPr lang=\"en\" sz=\"1100\"/><a:t>{}</a:t></a:r>", escape(text));
                    segment.replacen("<a:r><a:t></a:t></a:r>", &run, 1)
                }
                None => segment.to_string(),
            }
        })
        .collect()
}

/// The due-date cell (N) is one narrow column; centered text spills left over the divider.
/// Merge N:R on each filled row so it centers inside the JATUH TEMPO column like its header.
fn merge_due_dates(xml: &str, values: &[(String, String)]) -> String {
    let rows: Vec<usize> = values
        .iter()
        .filter_map(|(cell, _)| cell.strip_prefix('N')?.parse().ok())
        .filter(|r| *r >= PTK_FIRST_ROW)
        .collect();
    let (Some(at), Some(count)) = (xml.find("</mergeCells>"), xml.find("<mergeCells count=\"")) else {
        return xml.to_string();
    };
    let digits = &xml[count + 19..];
    let Some(old) = digits[..digits.find('"').unwrap_or(0)].parse::<usize>().ok() else {
        return xml.to_string();
    };
    let merges: String = rows.iter().map(|r| format!("<mergeCell ref=\"N{r}:R{r}\"/>")).collect();
    let mut out = format!("{}{merges}{}", &xml[..at], &xml[at..]);
    out.replace_range(
        count + 19..count + 19 + old.to_string().len(),
        &(old + rows.len()).to_string(),
    );
    out
}

/// Patch the template: values, only the two SIM sheets visible, both forms fit to one A4 page.
pub fn fill_xlsx(template: &[u8], cells: &Cells) -> Result<Vec<u8>> {
    let msg = |e: &dyn std::fmt::Display| Error::msg(format!("Template cuti tidak bisa diproses: {e}"));
    let mut zin = zip::ZipArchive::new(Cursor::new(template)).map_err(|e| msg(&e))?;
    let mut zout = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);

    for i in 0..zin.len() {
        let mut file = zin.by_index(i).map_err(|e| msg(&e))?;
        let name = file.name().to_string();
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes).map_err(|e| msg(&e))?;
        drop(file);

        let patched = match name.as_str() {
            "xl/worksheets/sheet1.xml" => Some(fit_to_page(&set_cells(&utf8(&bytes)?, &cells.leave_form)?)),
            "xl/worksheets/sheet2.xml" => {
                let xml = merge_due_dates(&utf8(&bytes)?, &cells.handover_form);
                Some(fit_to_page(&set_cells(&xml, &cells.handover_form)?))
            }
            "xl/workbook.xml" => Some(
                utf8(&bytes)?
                    .replace(
                        "state=\"visible\" name=\"Form Cuti KMI\"",
                        "state=\"hidden\" name=\"Form Cuti KMI\"",
                    )
                    .replace(
                        "state=\"visible\" name=\"Form PTK KMI\"",
                        "state=\"hidden\" name=\"Form PTK KMI\"",
                    ),
            ),
            "xl/drawings/drawing1.xml" => Some(set_name_boxes(&utf8(&bytes)?, &cells.name_boxes)),
            _ => None,
        };
        if let Some(text) = patched {
            bytes = text.into_bytes();
        }
        zout.start_file(name, options).map_err(|e| msg(&e))?;
        zout.write_all(&bytes).map_err(|e| msg(&e))?;
    }
    Ok(zout.finish().map_err(|e| msg(&e))?.into_inner())
}

fn utf8(bytes: &[u8]) -> Result<String> {
    String::from_utf8(bytes.to_vec()).map_err(|e| Error::msg(format!("Template cuti tidak valid: {e}")))
}

fn fit_to_page(sheet: &str) -> String {
    sheet
        .replace("<pageSetUpPr/>", "<pageSetUpPr fitToPage=\"1\"/>")
        .replace(
            "<pageSetup paperSize=\"9\" scale=\"75\" orientation=\"portrait\"/>",
            "<pageSetup paperSize=\"9\" fitToWidth=\"1\" fitToHeight=\"1\" orientation=\"portrait\"/>",
        )
}

pub fn storage_dir() -> PathBuf {
    PathBuf::from(std::env::var("LEAVE_STORAGE_DIR").unwrap_or_else(|_| "storage/leave".into()))
}

fn template_path() -> Result<PathBuf> {
    std::env::var("LEAVE_TEMPLATE_PATH")
        .map(PathBuf::from)
        .map_err(|_| Error::msg("LEAVE_TEMPLATE_PATH belum diatur di .env"))
}

/// Fill the template and convert it to `out` with LibreOffice (`soffice`).
// ponytail: shells out per request; fine for a handful of leave forms a month. Queue it if volume grows.
pub async fn generate_pdf(data: &DocumentData, out: &Path) -> Result<()> {
    let io = |e: std::io::Error| Error::msg(format!("Pembuatan PDF gagal: {e}"));
    let template = tokio::fs::read(template_path()?).await.map_err(io)?;
    let xlsx = fill_xlsx(&template, &cells(data))?;

    if let Some(dir) = out.parent() {
        tokio::fs::create_dir_all(dir).await.map_err(io)?;
    }
    let work = out.with_extension("work");
    tokio::fs::create_dir_all(&work).await.map_err(io)?;
    let work = tokio::fs::canonicalize(&work).await.map_err(io)?;
    tokio::fs::write(work.join("form.xlsx"), xlsx).await.map_err(io)?;

    // A private profile dir lets two conversions run at once.
    let status = tokio::process::Command::new("soffice")
        .arg(format!(
            "-env:UserInstallation=file://{}",
            work.join("profile").display()
        ))
        .args(["--headless", "--convert-to", "pdf", "--outdir"])
        .arg(&work)
        .arg(work.join("form.xlsx"))
        .output()
        .await
        .map_err(io)?;

    let produced = work.join("form.pdf");
    let result = if status.status.success() && produced.exists() {
        tokio::fs::rename(&produced, out).await.map_err(io)
    } else {
        Err(Error::msg(format!(
            "soffice gagal: {}",
            String::from_utf8_lossy(&status.stderr).trim()
        )))
    };
    let _ = tokio::fs::remove_dir_all(&work).await;
    result
}
