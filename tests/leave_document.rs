//! Leave PDF: cell map and template patching. Conversion (`soffice`) is not exercised here;
//! run `LEAVE_TEMPLATE_PATH=... cargo test --test leave_document -- --ignored` to try it for real.
#![expect(
    clippy::print_stderr,
    reason = "the test says on stderr why it skipped when the template path is unset"
)]

use app::actions::leave_document::{DocumentData, cells, fill_xlsx, generate_pdf, long_date};
use app::models::{EmployeeProfile, LeaveHandoverTask, LeaveRequest};
use laravel::testing::prelude::*;
use laravel::time::civil::date;

async fn data() -> DocumentData {
    let profile = EmployeeProfile::factory().create().await.expect("profile");
    let leave = LeaveRequest::factory()
        .state(|l, _| {
            l.start_date(date(2026, 12, 21))
                .end_date(date(2026, 12, 22))
                .return_date(date(2026, 12, 23))
                .total_days(2)
                .notes("Cuti & liburan <ok>")
        })
        .create()
        .await
        .expect("leave");
    let task = LeaveHandoverTask::factory()
        .state(move |t, _| t.leave_request_id(leave.id).description("Support Melawai"))
        .create()
        .await
        .expect("task");
    DocumentData {
        profile,
        leave,
        handover: vec![task],
    }
}

fn value<'a>(list: &'a [(String, String)], cell: &str) -> Option<&'a str> {
    list.iter().find(|(c, _)| c == cell).map(|(_, v)| v.as_str())
}

#[test]
fn indonesian_long_date() {
    assert_eq!(long_date(date(2026, 12, 21)), "21 Desember 2026");
}

#[laravel::test]
async fn cell_map_ticks_the_right_boxes(_app: Application) {
    let c = cells(&data().await);
    // factory: male, it_dev, senior_staff, annual, head_office
    for cell in ["G9", "I14", "N18", "G29", "N3"] {
        assert_eq!(value(&c.leave_form, cell), Some("✓"), "{cell}");
    }
    assert_eq!(value(&c.leave_form, "I9"), None, "female stays empty");
    assert_eq!(value(&c.leave_form, "G26"), Some("21 Desember 2026"));
    assert_eq!(value(&c.leave_form, "M26"), Some("2"));
    assert_eq!(value(&c.handover_form, "C22"), Some("Support Melawai"));
    assert_eq!(c.name_boxes.len(), 2);
}

#[laravel::test]
async fn template_is_patched_and_text_is_escaped(_app: Application) {
    let Ok(path) = std::env::var("LEAVE_TEMPLATE_PATH") else {
        eprintln!("skipped: LEAVE_TEMPLATE_PATH not set");
        return;
    };
    let template = std::fs::read(path).expect("template");
    let out = fill_xlsx(&template, &cells(&data().await)).expect("filled");

    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(out)).expect("valid zip");
    let mut sheet = String::new();
    std::io::Read::read_to_string(&mut zip.by_name("xl/worksheets/sheet1.xml").unwrap(), &mut sheet).unwrap();
    assert!(sheet.contains("Cuti &amp; liburan &lt;ok&gt;"));
    assert!(sheet.contains("fitToPage=\"1\""));
    assert!(zip.by_name("xl/drawings/drawing1.xml").is_ok(), "drawings survive");

    let mut read = |name: &str| {
        let mut text = String::new();
        std::io::Read::read_to_string(&mut zip.by_name(name).unwrap(), &mut text).unwrap();
        text
    };
    let handover = read("xl/worksheets/sheet2.xml");
    for (xml, cell) in [(&sheet, "A72"), (&handover, "A52")] {
        let last = &xml[xml.find(&format!("<c r=\"{cell}\"")).expect("last cell")..];
        assert!(last[..last.find("</c>").unwrap()].contains("inlineStr"), "{cell} fixes the scale");
    }
    assert!(handover.contains("ref=\"C44:E44\"") && handover.contains("ref=\"G44:J44\""));
    let styles = read("xl/styles.xml");
    let line = &styles[styles.find("<xf borderId=\"63\" ").expect("signature line style")..];
    assert!(line[..line.find("</xf>").unwrap()].contains("horizontal=\"center\""));
}

#[laravel::test]
#[ignore = "needs soffice and LEAVE_TEMPLATE_PATH"]
async fn converts_to_pdf(_app: Application) {
    let out = std::path::PathBuf::from(std::env::var("TMPDIR").unwrap_or("/tmp".into())).join("leave-test.pdf");
    generate_pdf(&data().await, &out).await.expect("pdf");
    assert!(std::fs::read(&out).unwrap().starts_with(b"%PDF"));
}
