//! Day-1 cutover readiness. Every checklist item is derived from what is already in the local
//! database, so the page and `kpi:cutover` can be read with TaskMgr unreachable.

use crate::actions::periods::current_period;
use crate::actions::plan::week_start;
use crate::models::{
    Assessment, ExportRun, IntegrationOutbox, Module, Note, PlanItem, Product, SupportCapture, User, VERIFIED,
    WorklogEntry,
};
use laravel::Result;
use serde::Serialize;

/// Outbox rows in this state wait for a human: the send may have reached TaskMgr, so nothing
/// retries them automatically and a worklog could be lost unnoticed.
const OUTBOX_NEEDS_CHECK: &str = "needs_check";

/// One readiness line. `key` is a stable identifier, so tests and the UI never match on the label.
#[derive(Serialize)]
pub struct CheckItem {
    pub key: String,
    pub label: String,
    pub detail: String,
    pub ok: bool,
}

/// One step of the one-page team guide shown next to the checklist.
#[derive(Serialize)]
pub struct GuideSection {
    pub title: String,
    pub steps: Vec<String>,
}

fn item(key: &str, label: &str, ok: bool, detail: String) -> CheckItem {
    CheckItem {
        key: key.to_string(),
        label: label.to_string(),
        detail,
        ok,
    }
}

/// The cutover checklist in cutover order: mirrors, the team's week, the daily loop, then the
/// monthly close.
pub async fn checklist() -> Result<Vec<CheckItem>> {
    let employees = User::query()
        .filter(User::taskmgr_username.is_not_null())
        .filter(User::level.is_in(["lead", "anggota"]))
        .count()
        .await?;
    let products = Product::query().count().await?;
    let modules = Module::query().count().await?;
    let week = week_start(laravel::time::today());
    let weekly_plan = PlanItem::query().filter(PlanItem::week.eq(week)).count().await?;
    let worklogs = WorklogEntry::query().count().await?;
    let failed_worklogs = IntegrationOutbox::query()
        .filter(IntegrationOutbox::status.eq(OUTBOX_NEEDS_CHECK))
        .count()
        .await?;
    let supports = SupportCapture::query().count().await?;
    let verified_notes = Note::query().filter(Note::status.eq(VERIFIED)).count().await?;
    let assessments = Assessment::query()
        .filter(Assessment::period.eq(current_period()))
        .count()
        .await?;
    let exports = ExportRun::query().count().await?;

    Ok(vec![
        item(
            "employees",
            "Akun TaskMgr terhubung",
            employees > 0,
            format!("{employees} akun terhubung TaskMgr"),
        ),
        item(
            "products",
            "Produk tim tersedia",
            products > 0,
            format!("{products} produk"),
        ),
        item(
            "modules",
            "Modul produk tersedia",
            modules > 0,
            format!("{modules} modul"),
        ),
        item(
            "weekly_plan",
            "Plan minggu ini terisi",
            weekly_plan > 0,
            format!("{weekly_plan} item minggu ini"),
        ),
        item(
            "worklog",
            "Worklog tercatat dan terkirim",
            worklogs > 0 && failed_worklogs == 0,
            format!("{worklogs} entri, {failed_worklogs} gagal"),
        ),
        item(
            "support",
            "Support tercatat",
            supports > 0,
            format!("{supports} tiket support"),
        ),
        item(
            "notes",
            "Catatan terverifikasi",
            verified_notes > 0,
            format!("{verified_notes} catatan terverifikasi"),
        ),
        item(
            "assessments",
            "Penilaian bulan ini",
            assessments > 0,
            format!("{assessments} penilaian bulan ini"),
        ),
        item(
            "period_export",
            "Ekspor periode",
            exports > 0,
            format!("{exports} ekspor"),
        ),
    ])
}

/// The one-page team guide, in cutover order. Mirrors `docs/design/day1-cutover-guide.md`.
pub fn guide() -> Vec<GuideSection> {
    let sections = [
        (
            "Tarik master TaskMgr",
            vec![
                "Jalankan `cargo run -- taskmgr:pull-master` untuk menarik produk dan modul.",
                "Buka /products dan pastikan produk tim muncul.",
            ],
        ),
        (
            "Hubungkan akun dan tarik karyawan",
            vec![
                "Jalankan `cargo run -- taskmgr:pull-users` agar username TaskMgr tersimpan.",
                "Beri peran: `cargo run -- users:role <username> anggota` atau `lead`.",
                "Minta setiap anggota masuk sekali dengan akun TaskMgr-nya.",
            ],
        ),
        (
            "Pilih produk tim",
            vec![
                "Buka /products, tandai produk yang dikerjakan tim sebagai Sync.",
                "Tekan Sync untuk menarik task produk itu ke mirror lokal.",
            ],
        ),
        (
            "Uji tulis saat TaskMgr mati",
            vec![
                "Catat worklog saat TaskMgr tidak bisa dihubungi: entri tetap tersimpan dan antre.",
                "Setelah TaskMgr hidup dan login ulang, tekan Kirim di /worklogs (atau /worklogs/flush).",
            ],
        ),
        (
            "Latihan harian",
            vec![
                "Isi plan minggu ini di /plans.",
                "Ambil task di /tasks, catat worklog dari halaman task.",
                "Catat permintaan bantuan di /supports dan bukti kerja di /notes.",
            ],
        ),
        (
            "Penilaian bulanan dan backfill",
            vec![
                "Isi penilaian di /assessments untuk periode berjalan.",
                "Lengkapi data hari yang terlewat di /backfill.",
            ],
        ),
        (
            "Ekspor periode dan kunci",
            vec![
                "Buka /periods, unduh CSV atau JSON untuk periode berjalan.",
                "Tekan Kunci periode setelah ekspor diperiksa.",
            ],
        ),
        (
            "Serah terima dan kontak",
            vec![
                "Jalankan `cargo run -- kpi:cutover` sampai semua item [OK].",
                "Simpan panduan ini; tanya Lead tim bila ada item yang tetap BELUM.",
            ],
        ),
    ];

    sections
        .into_iter()
        .map(|(title, steps)| GuideSection {
            title: title.to_string(),
            steps: steps.into_iter().map(str::to_string).collect(),
        })
        .collect()
}
