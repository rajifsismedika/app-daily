# Progress & Resume State — Aplikasi KPI Tim Developer

Entrypoint untuk melanjutkan pekerjaan tanpa riwayat chat. Baca ini dulu, lalu dokumen rujukan yang
disebut. Otoritas: [`kpi-app-overview.md`](design/kpi-app-overview.md) (keputusan & fitur) →
[`integration-architecture.md`](design/integration-architecture.md) (batas sistem & kepemilikan data) →
[`kpi-app-execution-plan.md`](design/kpi-app-execution-plan.md) (skema, aturan, slice) → berkas ini
(status).

Terakhir diperbarui: 11 Des 2026.

## Status sekarang

Fase: **Day-1**, slice **S2 sedang dikerjakan**, digabung dengan **P0 arsitektur integrasi** (keputusan
arsitektur 11 Des, lihat `design/integration-architecture.md` §8). S0 dan S1 sudah selesai dan terverifikasi,
ditambah **manajemen peran (F1) sudah jalan** memakai `spatie-laravel-permission` 0.1.5.

Posisi yang mengikat sekarang: TaskMgr tetap sistem pencatat task; aplikasi ini workspace harian + lapisan
data KPI, bukan task manager kedua. Tidak ada task/nomor task lokal, layar tidak memanggil TaskMgr saat
request, rujukan ke sistem lain lewat `external_refs` (detail: `integration-architecture.md`).

| Slice | Isi | Status |
| --- | --- | --- |
| S0 | Fondasi: PostgreSQL, migrasi awal, layout + navigasi, konfigurasi TaskMgr | DONE |
| S1 | Login TaskMgr + fallback + identitas karyawan | DONE |
| F1 | Manajemen peran (Anggota/Lead) + halaman Karyawan | DONE |
| S2 | Halaman Produk + sinkronisasi task | IN_PROGRESS |
| S3–S10 | Plan POA, worklog, support, catatan, penilaian, backfill, ekspor, cutover | READY (belum mulai) |

## Sedang dikerjakan (S2 + P0 arsitektur)

Sudah ada di working tree, belum di-commit:

- Migrasi: `2026_12_10_065923_create_products_table.rs`, `..._create_tasks_cache_table.rs`,
  `..._create_sync_runs_table.rs` (ketiganya sudah berisi kolom, bukan scaffold kosong).
- Model `Product`, `TaskCache`, `SyncRun`; action `actions/taskmgr/{catalog,tasks}.rs`, `actions/sync.rs`
  (`SyncProductJob`, `SyncAllProductsJob`); handler `products.rs`; route `/products`, `/products/sync`,
  `/products/toggle-sync`, `/products/{code}/tasks`; halaman `Products/Index.vue`.
- Tes `tests/products.rs` baru mencakup tamu ditolak dan halaman produk berbagi `auth` datar.

Sisa S2 sebelum dianggap selesai:

1. P0 arsitektur (`design/integration-architecture.md` §8): `tasks_cache` → `system` + `external_id`
   (`unique (system, external_id)`); migration + model `external_refs` dengan helper `link`/`ref_of`;
   klien TaskMgr pindah ke `src/integration/taskmgr/` di balik trait `TaskCatalog`/`TaskWriter`;
   sesuai keputusan 12–16 overview.
2. `toggle_sync` wajib memicu sinkronisasi saat dicentang (sekarang hanya mengubah flag) dan berhenti
   memperbarui saat dilepas.
3. Tes kriteria S2: centang produk baru → task muncul; lepas centang → pembaruan berhenti, data lama tetap;
   produk lain tidak pernah ikut tertarik; banner "sinkron terakhir" memakai `sync_runs`.

Kriteria selesai S2 (dari rencana eksekusi): mencentang produk baru memunculkan task-nya, melepas centang
menghentikan pembaruan tanpa menghapus data lama, produk lain tidak pernah ikut tertarik.

Catatan: frontend sudah **Vue 3 + Inertia v3** (`resources/js/app.ts`, halaman `.vue`, layout persisten
`layouts/AppLayout.vue` dipasang lewat opsi `layout` di `createInertiaApp`; Login/Error/Welcome tanpa layout).
Tipe shared props ada di `resources/js/types/inertia.d.ts` (augmentasi `InertiaConfig.sharedPageProps`).
Title halaman diset di server dengan `head::merge(Head::new().title(..))`, bukan `<Head>` di client.

## Selesai yang perlu diketahui

F1 manajemen peran (11 Des, working tree):

- Paket `spatie-laravel-permission` 0.1.5 (crates.io). Provider didaftarkan di `src/app.rs` dengan
  `service_provider::<User, spatie_permission::Role>()`; tabel `roles`/`permissions` + 3 pivot dibuat oleh
  `database/migrations/2026_12_11_104802_create_permission_tables.rs` yang memanggil `spatie_permission::migrate`.
- Katalog peran ada di `src/actions/roles.rs`: `AppRole::Anggota` (tanpa permission) dan `AppRole::Lead`
  (`team.view`, `plans.manage`, `evidence.verify`, `reviews.manage`, `periods.manage`, `products.manage`,
  `employees.manage`). `sync_roles_and_permissions()` idempoten: dipanggil seeder, `users:role`, dan halaman
  Karyawan.
- Login: akun dengan `left_at` sudah lewat ditolak ("Akun ini sudah tidak aktif"); user baru otomatis dapat
  peran `anggota` lewat `ensure_default_role`.
- Otorisasi: `UserPolicy::update` (halaman Karyawan) dan `ProductPolicy::manage` (halaman Produk + aksi sync)
  memakai `spatie_permission::permission_to(..)`; anggota dapat 404 untuk data orang lain dan 403 untuk
  halaman khusus Lead. Menolak perubahan peran milik sendiri selalu 403.
- Lead terakhir tidak bisa diturunkan: dicek di `employees::update` dan `users:role`
  (`would_leave_zero_leads`).
- Command `users:role <username> anggota|lead` (`src/console/roles.rs`) untuk menetapkan Lead pertama.
- Route baru: `GET /employees`, `PUT /employees/{user}`.
- Frontend: `resources/js/pages/Employees/Index.vue` (tabel + edit inline), navigasi menyembunyikan
  Produk/Karyawan untuk Anggota, shared prop `can: { permissions, roles }` di `handle_inertia_requests.rs`
  dan `types/inertia.d.ts`.

Catatan paket: docs `spatie-laravel-permission` menyatakan PostgreSQL/MySQL hanya dicek kompilasi, bukan uji
runtime. Kita sudah membuktikan jalurnya di Postgres lokal lewat `tests/permissions.rs`.

S0/S1 (commit `70bf406`):

- `users` diperluas: `taskmgr_username` (unik), `taskmgr_user_id`, `level`, `joined_at`, `left_at`.
- Tabel `login_fallbacks` menyimpan bcrypt hash password TaskMgr; diperbarui setiap login sukses, dipakai saat
  TaskMgr tidak merespons. Tanpa masa berlaku.
- Login: `POST /api/v1/auth/login` ke TaskMgr → tiga hasil (Authenticated / Rejected / Unreachable). Rejected →
  pesan di halaman login; Unreachable → jalur fallback.
- Route: `/login` (guest), `/` + `POST /logout` (wajib login). `/about` memuat halaman Welcome bawaan.
- Inertia share: `auth` (id, name, level, taskmgrUsername), `limitedMode`, `status`, `error`.
- Halaman: `Auth/Login.vue`, `Home.vue` (kerangka 7 modul, banner mode terbatas); layout `AppLayout.vue`.

## Blocker

Tidak ada blocker teknis. Satu keputusan produk masih terbuka (bukan penghalang): bentuk kolom unduhan Odoo
untuk rekonsiliasi F2 — lihat §9 overview. Untuk verifikasi S2 end-to-end, `TASKMGR_API_TOKEN` perlu diisi
dulu (lihat Catatan lingkungan).

## Verifikasi: cara dan hasil terakhir

    cd ~/rust/example-app
    docker start kpi-postgres        # pastikan PG jalan (OrbStack)
    cargo run -- migrate
    cargo test                       # hasil terakhir (11 Des): 25 tes, semua lulus
    npm run types:check              # vue-tsc, bersih
    npm run check                    # vp check (format + lint type-aware), bersih
    npm run build                    # lulus
    cargo clippy --all-targets       # tanpa peringatan
    npm run dev                      # server 8000 + queue + vite 5173

Uji manual terakhir (11 Des, headless Chrome): `/login` dan `/about` ter-mount oleh Vue (`data-v-app`), title
server `Masuk · KPI Tim Developer`; `GET /` → 302 ke `/login`. Ulang via `cargo run -- serve --port 8010`:
`/login` 200, `/` 302, `/products` 302 (belum login).

## Catatan lingkungan (hasil temuan, bukan asumsi)

- PostgreSQL lokal jalan di OrbStack: container `kpi-postgres` (postgres:17-alpine, volume `kpi_pgdata`, port
  5432), UI web `kpi-pgweb` di `http://localhost:8081`. Adminer sudah dihapus.
- `psql` tidak ada di macOS host; pakai `docker exec kpi-postgres psql -U postgres -d laravel`.
- **Port 8000 bisa bentrok** dengan proyek lain (`~/rust/example-laravel-rust` dengan nodemon). Cek dulu
  (`lsof -nP -iTCP:8000 -sTCP:LISTEN`); bila terpakai, jalankan `cargo run -- serve --port 8010`. Saat
  diperiksa 11 Des 2026, port 8000 dan 5173 sedang bebas.
- **Env TaskMgr belum diisi.** `.env` dan `.env.example` tidak memuat `TASKMGR_BASE_URL` maupun
  `TASKMGR_API_TOKEN`. Aplikasi tetap boot (nilainya kosong karena field `String` tanpa `required`), jadi
  kegagalannya baru terlihat sebagai 401 saat sinkron produk/master. Isi dulu sebelum menguji S2 end-to-end.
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
- Route param pakai kurung kurawal `/{product_code}` + extractor `Params<String>`; `/:x` membuat app panik
  saat boot ("routes are invalid").
- Handler POST yang dipanggil dari Inertia harus membalas `Redirect::back()`, bukan JSON.
- `@inertiajs/vite` dan `@inertiajs/vue3` harus satu versi; bila `@inertiajs/core` terduplikasi, augmentasi
  `InertiaConfig` tidak terbaca (props bertipe `{}`). Cek `npm ls @inertiajs/core`.
- `vue-tsc` dipin `~3.3` karena peer Vite Plus; `vp check` butuh shim `types/vue-shims.d.ts` untuk impor `.vue`
  dari `.ts`.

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

1. Selesaikan S2 + P0: skema `system`/`external_id`, `external_refs`, trait `TaskCatalog`/`TaskWriter`,
   `toggle_sync` memicu job, tes kriteria S2. Lalu commit (migration + model + action + halaman + dokumen).
2. Lanjut S3 (Plan POA inline + ekspor TSV) — format ekspor wajib mengikuti §5.11 overview; rujukan task
   lewat `external_refs`, bukan kolom baru.
3. Setelah S4–S6 hidup, kerjakan P1 integrasi (`design/integration-architecture.md` §8): `api_clients` +
   endpoint baca `/api/v1/*`, `integration_outbox` + satu konsumen webhook nyata.

Aturan yang harus dipegang saat mengerjakan slice berikutnya: tidak ada task/nomor task lokal, layar tidak
memanggil TaskMgr saat request, nama master disimpan sebagai kode, dan rujukan sistem lain lewat
`external_refs` (`design/integration-architecture.md` §2).

Catatan: berkas ini adalah entrypoint status. Bila ada dokumen yang bertentangan, `integration-architecture.md`
(batas sistem), overview, dan rencana eksekusi yang menang; perbarui berkas ini agar tidak menjadi sumber
usang.
