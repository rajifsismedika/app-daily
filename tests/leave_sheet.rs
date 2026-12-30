//! Form cuti di editor Excel: isian awal, baca balik sel, dan panggilan dari OnlyOffice.

use std::io::{Cursor, Write};

use app::actions::leave_document::{Cells, fill_xlsx};
use app::actions::leave_sheet::{self, editable, parse, parse_date, read};
use app::actions::roles::sync_roles_and_permissions;
use app::models::User;
use laravel::testing::prelude::*;
use laravel::time::civil::date;
use spatie_permission::HasRoles;

/// Just enough of the printed form: every input cell on the two sheets, one locked style.
fn blank_workbook(form: &[(&str, &str)], ptk: &[(&str, &str)]) -> Vec<u8> {
    let sheet = |cells: &[(&str, &str)]| {
        let mut rows = std::collections::BTreeMap::<u32, String>::new();
        for (cell, _) in cells {
            let row: u32 = cell[1..].parse().expect("row");
            rows.entry(row)
                .or_default()
                .push_str(&format!("<c r=\"{cell}\" s=\"0\"/>"));
        }
        let rows: String = rows
            .iter()
            .map(|(n, cells)| format!("<row r=\"{n}\">{cells}</row>"))
            .collect();
        format!(
            "<worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\">\
             <sheetData>{rows}</sheetData></worksheet>"
        )
    };
    let ns = "http://schemas.openxmlformats.org";
    let parts = [
        (
            "_rels/.rels",
            format!(
                "<Relationships xmlns=\"{ns}/package/2006/relationships\">\
                 <Relationship Id=\"r0\" Type=\"{ns}/officeDocument/2006/relationships/officeDocument\" Target=\"xl/workbook.xml\"/>\
                 </Relationships>"
            ),
        ),
        (
            "xl/workbook.xml",
            format!(
                "<workbook xmlns=\"{ns}/spreadsheetml/2006/main\" xmlns:r=\"{ns}/officeDocument/2006/relationships\">\
                 <sheets><sheet name=\"Form Cuti SIM\" sheetId=\"1\" r:id=\"r1\"/>\
                 <sheet name=\"FORM PTK\" sheetId=\"2\" r:id=\"r2\"/></sheets></workbook>"
            ),
        ),
        (
            "xl/_rels/workbook.xml.rels",
            format!(
                "<Relationships xmlns=\"{ns}/package/2006/relationships\">\
                 <Relationship Id=\"r1\" Type=\"{ns}/officeDocument/2006/relationships/worksheet\" Target=\"worksheets/sheet1.xml\"/>\
                 <Relationship Id=\"r2\" Type=\"{ns}/officeDocument/2006/relationships/worksheet\" Target=\"worksheets/sheet2.xml\"/>\
                 </Relationships>"
            ),
        ),
        (
            "xl/styles.xml",
            format!(
                "<styleSheet xmlns=\"{ns}/spreadsheetml/2006/main\"><cellXfs count=\"1\">\
                 <xf numFmtId=\"0\" xfId=\"0\"/></cellXfs></styleSheet>"
            ),
        ),
        ("xl/worksheets/sheet1.xml", sheet(form)),
        ("xl/worksheets/sheet2.xml", sheet(ptk)),
    ];
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, body) in parts {
        zip.start_file(name, zip::write::SimpleFileOptions::default())
            .expect("entry");
        zip.write_all(body.as_bytes()).expect("write");
    }
    zip.finish().expect("zip").into_inner()
}

const FORM: [(&str, &str); 19] = [
    ("G8", "Iqbal"),
    ("O8", "SM1"),
    ("G9", "v"),
    ("G10", "Jakarta"),
    ("O10", "081234"),
    ("G11", "01/02/1995"),
    ("O11", "iqbal@example.test"),
    ("G12", "Jl. A"),
    ("N3", "v"),
    ("I14", "v"),
    ("N18", "v"),
    ("G22", "Rajif"),
    ("G26", "4 Januari 2027"),
    ("G27", "5 Januari 2027"),
    ("G28", ""),
    ("G29", ""),
    ("P29", "v"),
    ("G31", "(Umroh) Ibadah"),
    ("G35", "Mekah"),
];

const PTK: [(&str, &str); 5] = [
    ("O8", "Hanif"),
    ("O10", "IT. Dev./Developer"),
    ("O12", "staf"),
    ("C22", "Handle bug"),
    ("N22", "4 Januari 2027"),
];

/// The synthetic workbook carries only the cells this scenario fills; the rest read as empty.
fn filled() -> Vec<u8> {
    let owned = |cells: &[(&str, &str)]| cells.iter().map(|(c, v)| (c.to_string(), v.to_string())).collect();
    let cells = Cells {
        leave_form: owned(&FORM),
        handover_form: owned(&PTK),
        name_boxes: Vec::new(),
    };
    editable(&blank_workbook(&FORM, &PTK), &cells).expect("editable")
}

#[test]
fn dates_are_read_the_ways_people_type_them() {
    let expected = Some(date(2027, 1, 4));
    for text in ["4 Januari 2027", "04/01/2027", "4-1-2027", "2027-01-04", "4 jan 2027"] {
        assert_eq!(parse_date(text), expected, "{text}");
    }
    assert_eq!(parse_date("besok"), None);
    assert_eq!(parse_date("31/02/2027"), None);
}

#[test]
fn filled_cells_become_profile_and_request_fields() {
    let values = read(&filled()).expect("readable");
    let (profile, fields) = parse(&values, "hanif@example.test", "rajif@example.test").expect("valid");

    assert_eq!(profile.phone, "081234", "leading zero survives");
    assert_eq!(profile.gender, "male");
    assert_eq!(profile.department_code, "it_dev");
    assert_eq!(fields.leave_type, "other");
    assert_eq!(fields.leave_type_other.as_deref(), Some("Umroh"));
    assert_eq!(fields.notes, "Ibadah");
    assert_eq!(fields.replacement_position_code, "staff");
    assert_eq!(fields.start_date, date(2027, 1, 4));
    assert_eq!(fields.return_date, None);
    assert_eq!(fields.handover.len(), 1);
}

#[test]
fn two_ticks_and_a_bad_date_are_rejected() {
    let mut values = read(&filled()).expect("readable");
    values.form.insert("I9".into(), "v".into());
    values.form.insert("G26".into(), "besok".into());
    assert!(parse(&values, "", "").is_err());
}

#[laravel::test]
async fn the_document_server_needs_a_token(app: Application) {
    sync_roles_and_permissions().await.expect("roles synced");
    let me = User::factory().taskmgr("me").create().await.expect("user");
    me.assign_role("anggota").await.expect("role");
    let sheet = laravel::model::create!(app::models::LeaveSheet {
        employee_id: me.id as i64,
        leave_request_id: None::<i64>,
        replacement_email: String::new(),
        supervisor_email: String::new(),
        file_version: 1,
        revision: 0,
        error: None::<String>,
    })
    .await
    .expect("sheet");

    app.get(format!("/api/v1/onlyoffice/leave-sheets/{}/file?token=nope", sheet.id))
        .await
        .assert_unauthorized();
    assert!(!leave_sheet::owns_token(&Default::default(), sheet.id, "nope"));
}

/// The real printed form survives unlocking and reads back. `SHEET_OUT=<path>` keeps the file.
#[test]
#[ignore = "needs LEAVE_TEMPLATE_PATH"]
fn real_template_reads_back_what_was_written() {
    let template = std::fs::read(std::env::var("LEAVE_TEMPLATE_PATH").expect("env")).expect("template");
    let owned = |cells: &[(&str, &str)]| {
        cells
            .iter()
            .map(|(c, v)| (c.to_string(), v.to_string()))
            .collect::<Vec<_>>()
    };
    let mut cells = Cells {
        leave_form: owned(&FORM),
        handover_form: owned(&PTK),
        name_boxes: Vec::new(),
    };
    // Empty inputs must be unlocked too, so the user can type into them.
    cells.leave_form.extend(owned(&[("O9", ""), ("I9", ""), ("N5", "")]));
    cells.handover_form.extend(owned(&[("C23", ""), ("N23", "")]));
    let filled = fill_xlsx(&template, &Cells::default()).expect("fill");
    let xlsx = editable(&filled, &cells).expect("editable");
    if let Ok(out) = std::env::var("SHEET_OUT") {
        std::fs::write(out, &xlsx).expect("write");
    }
    let (_, fields) = parse(&read(&xlsx).expect("readable"), "a@b.c", "d@e.f").expect("valid");
    assert_eq!(fields.handover.len(), 1);
}
