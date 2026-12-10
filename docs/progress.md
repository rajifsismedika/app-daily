# Progress & Resume State — Aplikasi KPI Tim Developer

Entrypoint untuk melanjutkan pekerjaan tanpa riwayat chat. Baca ini dulu, lalu dokumen rujukan yang
disebut. Otoritas: [`kpi-app-overview.md`](design/kpi-app-overview.md) (keputusan & fitur) →
[`kpi-app-execution-plan.md`](design/kpi-app-execution-plan.md) (skema, aturan, slice) → berkas ini
(status).

Terakhir diperbarui: 10 Des 2026.

## Status sekarang

Fase: **Day-1**, slice **S2 sedang dikerjakan**. S0 dan S1 sudah selesai dan terverifikasi.

| Slice | Isi | Status |
| --- | --- | --- |
| S0 | Fondasi: PostgreSQL, migrasi awal, layout + navigasi, konfigurasi TaskMgr | DONE |
| S1 | Login TaskMgr + fallback + identitas karyawan | DONE |
| S2 | Halaman Produk + sinkronisasi task | IN_PROGRESS |
| S3–S10 | Plan POA, worklog, support, catatan, penilaian, backfill, ekspor, cutover | READY (belum mulai) |

## Sedang dikerjakan (S2)

Yang sudah ada di working tree, belum di-commit dan belum ada isinya:

- `database/migrations/2026_12_10_065923_create_products_table.rs` (scaffold kosong)
- `database/migrations/2026_12_10_065935_create_tasks_cache_table.rs` (scaffold kosong)
- `database/migrations/2026_12_10_065943_create_sync_runs_table.rs` (scaffold kosong)

Yang belum dibuat: model `Product`/`TaskCache`/`SyncRun`, action `taskmgr/catalog.rs` + `taskmgr/tasks.rs` +
`sync/tasks.rs`, handler `products.rs`, route `/products*`, halaman `Products/Index.tsx`, tes.

Kriteria selesai S2 (dari rencana eksekusi): mencentang produk baru memunculkan task-nya, melepas centang
menghentikan pembaruan tanpa menghapus data lama, produk lain tidak pernah ikut tertarik.

## Selesai yang perlu diketahui

S0/S1 (commit `70bf406`):

- `users` diperluas: `taskmgr_username` (unik), `taskmgr_user_id`, `level`, `joined_at`, `left_at`.
- Tabel `login_fallbacks` menyimpan bcrypt hash password TaskMgr; diperbarui setiap login sukses, dipakai saat
  TaskMgr tidak merespons. Tanpa masa berlaku.
- Login: `POST /api/v1/auth/login` ke TaskMgr → tiga hasil (Authenticated / Rejected / Unreachable). Rejected →
  pesan di halaman login; Unreachable → jalur fallback.
- Route: `/login` (guest), `/` + `POST /logout` (wajib login). `/about` memuat halaman Welcome bawaan.
- Inertia share: `auth` (id, name, level, taskmgrUsername), `limitedMode`, `status`, `error`.
- Halaman: `Auth/Login.tsx`, `Home.tsx` (kerangka 7 modul, banner mode terbatas).

## Blocker

Tidak ada blocker teknis. Satu keputusan produk masih terbuka (bukan penghalang): bentuk kolom unduhan Odoo
untuk rekonsiliasi F2 — lihat §9 overview.

## Verifikasi: cara dan hasil terakhir

    cd ~/rust/example-app
    docker start kpi-postgres        # pastikan PG jalan (OrbStack)
    cargo run -- migrate
    cargo test                       # hasil terakhir: 8 tes, semua lulus
    npm run types:check              # bersih
    cargo clippy --all-targets       # tanpa peringatan
    npm run dev                      # server 8000 + queue + vite 5173

Uji manual terakhir: `GET /login` → 200 (root Inertia + aset dev Vite), `GET /` → 302 ke `/login`.

## Catatan lingkungan (hasil temuan, bukan asumsi)

- PostgreSQL lokal jalan di OrbStack: container `kpi-postgres` (postgres:17-alpine, volume `kpi_pgdata`, port
  5432), UI web `kpi-pgweb` di `http://localhost:8081`. Adminer sudah dihapus.
- `psql` tidak ada di macOS host; pakai `docker exec kpi-postgres psql -U postgres -d laravel`.
- **Port 8000 dipakai proyek lain** (`~/rust/example-laravel-rust` dengan nodemon). Untuk proyek ini: matikan
  dulu (`lsof -nP -iTCP:8000 -sTCP:LISTEN -t | xargs -r kill`) atau jalankan `cargo run -- serve --port 8010`.
- Tabel `users` mewajibkan `email` unik sehingga karyawan tanpa email dibuat dengan email sintetis
  `{username}@taskmgr.local`.

## Kuirk framework yang tidak jelas dari kode (mudah terulang)

- Guest harus diarahkan ke form login, bukan 401: anotasi handler form dengan `#[laravel::auth::page(login)]`.
  Tanpa itu `Authenticate` membalas 401 walau route `/login` ada.
- Struct input form memakai `#[laravel::input]` + `#[validate(anyone)]`, bukan `#[derive(Validate)]`.
  `#[derive(Validate)]` hanya untuk validasi manual, tidak membuat tipe bisa diekstrak dari request.
- Field password di form: `laravel::hash::Password`; untuk mengirimnya sebagai string pakai `as_str()`.
- Argumen handler yang membaca body (`Valid<T>`, `Request`) harus paling akhir.
- `props!` tidak bisa bersarang ke `props!`; kirim data bertingkat sebagai `serde_json::json!`.

## Kuirk TaskMgr yang menentukan desain (sumber: task-manager-openapi.yaml di task-mgr-mgr)

- **Worklog tidak punya API.** Penulisan hanya lewat form web `POST /tasks/:id/worklogs` dengan cookie sesi
  pengguna + `X-CSRF-Token`; balasan HTML tanpa ID. Yang menulis sudah ada di
  `task-viewer/server/routes/worklog.js`.
- Task API (`/api/v1/tasks`, `/api/v1/master/products`) memakai JWT dan mengembalikan ID.
- `TaskAPIResponse` **tidak** memuat username assignee — hanya `preAssignedUserID`, `takenByUserID`,
  `onHoldSetByUsername`. Jadi `tasks_cache` menyimpan ID, bukan username.
- Task create menerima `isSupport`, `isAdHoc`, `adHocRaisedBy`, `adHocReason`, `preAssignedUserID`, `reportedAt`
  — dipakai untuk support cepat (§5.6 overview).

## Langkah berikutnya

1. Selesaikan S2 sesuai kriteria di atas, lalu commit bersama tiga migration scaffold.
2. Lanjut S3 (Plan POA inline + ekspor TSV) — format ekspor wajib mengikuti §5.11 overview.

Catatan: berkas ini adalah entrypoint status. Bila ada dokumen yang bertentangan, overview dan rencana
eksekusi yang menang; perbarui berkas ini agar tidak menjadi sumber usang.
