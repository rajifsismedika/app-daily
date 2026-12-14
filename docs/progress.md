# Progress & Resume State — Aplikasi KPI Tim Developer

Entrypoint untuk melanjutkan pekerjaan tanpa riwayat chat. Baca ini dulu, lalu dokumen rujukan yang
disebut. Otoritas: [`kpi-app-overview.md`](design/kpi-app-overview.md) (keputusan & fitur) →
[`integration-architecture.md`](design/integration-architecture.md) (batas sistem & kepemilikan data) →
[`kpi-app-execution-plan.md`](design/kpi-app-execution-plan.md) (skema, aturan, slice) → berkas ini
(status).

Terakhir diperbarui: 14 Des 2026.

## Status sekarang

Fase: **Day-1**, S0–S2c selesai (termasuk P0 arsitektur integrasi), ditambah **F1 manajemen peran** dan
**penyempurnaan UI tugas (14 Des)**. Berikutnya: aksi tulis TaskMgr (Take/Dev Done/Worklog) lalu **S3**.

Posisi yang mengikat sekarang: TaskMgr tetap sistem pencatat task; aplikasi ini workspace harian + lapisan
data KPI, bukan task manager kedua. Tidak ada task/nomor task lokal, layar tidak memanggil TaskMgr saat
request, rujukan ke sistem lain lewat `external_refs` (detail: `integration-architecture.md`).

| Slice | Isi | Status |
| --- | --- | --- |
| S0 | Fondasi: PostgreSQL, migrasi awal, layout + navigasi, konfigurasi TaskMgr | DONE |
| S1 | Login TaskMgr + fallback + identitas karyawan | DONE |
| F1 | Manajemen peran (Anggota/Lead) + halaman Karyawan | DONE |
| S2 | Halaman Produk + sinkronisasi task | DONE |
| S2b | Halaman Task lintas produk (`/tasks`) — filter server-side + ekspor TSV | DONE |
| S2c | Tarik daftar karyawan dari TaskMgr → direktori lokal | DONE |
| S3–S10 | Plan POA, worklog, support, catatan, penilaian, backfill, ekspor, cutover | READY (belum mulai) |

## S2 + P0 arsitektur — SELESAI 11 Des

Terverifikasi hidup: 66 produk tersinkron dari TaskMgr, 1.245 task di `tasks_cache`, 33 sync run sukses.

- Integrasi TaskMgr satu pemilik di `src/integration/taskmgr/` (DTO + HTTP); `src/actions/taskmgr/`
  hanya re-export. Auth: JWT service account (`TASKMGR_SERVICE_USER`/`TASKMGR_SERVICE_PASSWORD`) di-cache
  20 menit; `TASKMGR_API_TOKEN` opsional.
- Kontrak API nyata: `GET /api/v1/master/products` → array dengan field `code`/`name`;
  `GET /api/v1/tasks?product=&page=&pageSize=` → `{items,total,page,pageSize}`, id = `taskID`.
- `tasks_cache` pakai `system` + `external_id` (unique); `external_refs` + helper `link`/`ref_of` ada.
- `sync_runs` punya `scope` (`catalog`|`product`) dan `product_code` nullable. Tarik master produk lewat
  tombol di halaman Produk (`POST /products/pull`, policy `products.manage`), hanya UI (tanpa console command).
- Halaman `Products/Tasks.vue` ada: filter (search, assignee, status, tanggal), tabel task + sort, panel
  detail, riwayat sync run per produk + retry, ekspor TSV.
- `toggle_sync` memicu sync saat dicentang; melepas centang menghentikan pembaruan tanpa menghapus data lama.

**Gotcha queue (penting):** job sync memakai `#[job(queue = "sync")]`, jadi worker WAJIB
`queue:work --queue=sync,default`. `npm run dev:queue` sudah diperbaiki; kalau menjalankan manual dan lupa
flag itu, `sync_runs` akan berhenti di status `running` selamanya.

### S2b — halaman Task lintas produk (`/tasks`)

- Menu **Task** di sidebar untuk semua user (bukan lead-only).
- Filter sepenuhnya server-side lewat query string: `product` (multi, comma), `status` (multi, comma),
  `assignee` (multi, comma + token `__unassigned__`), `q` (id/judul/assignee), `reported_from`/`reported_to`,
  `page`, `sort` (`reported` default | `status`). Halaman 50 baris.
- `DELETED` dikecualikan secara default; `?status=DELETED` menampilkannya, `?status=__all__` semua.
- Scope tetap: hanya task dari produk `is_synced = true`.
- `GET /tasks/export` mengembalikan TSV (header + baris terfilter, cap 10.000) sesuai filter aktif.
-- Catatan kuirk: framework hanya membaca nilai terakhir untuk query berulang, jadi multi-nilai WAJIB
  comma-separated (`?product=A,B`), bukan `?product=A&product=B`.

### S2c — tarik daftar karyawan dari TaskMgr

- Tombol **\"Tarik daftar karyawan dari TaskMgr\"** di halaman `/employees` (Lead only, policy `employees.manage`).
- Panggil `GET /api/v1/master/users` (TaskMgr) pakai service token → 70 user aktif (`id`, `displayName`, `username`, `role`).
- Upsert ke tabel `users` match by `taskmgr_user_id` (TaskMgr `id`):
  - `taskmgr_user_id` = TaskMgr `id`
  - `taskmgr_username` = TaskMgr `username`
  - `name` = `displayName` (fallback `username`) — **hanya di-create; manual edit di `/employees` tidak ditimpa**.
  - `email` = `{username}@taskmgr.local` (default, tidak diubah jika sudah ada).
- Kembalikan `(created, updated)` count → flash message + reload.
- Setelah tarik: direktori lokal berisi 70 karyawan, filter Assignee di `/tasks` dan `/products/{code}/tasks` menampilkan nama, bukan ID mentah.

Catatan: frontend sudah **Vue 3 + Inertia v3** (`resources/js/app.ts`, halaman `.vue`, layout persisten
`layouts/AppLayout.vue` dipasang lewat opsi `layout` di `createInertiaApp`; Login/Error/Welcome tanpa layout).
Tipe shared props ada di `resources/js/types/inertia.d.ts` (augmentasi `InertiaConfig.sharedPageProps`).
Title halaman diset di server dengan `head::merge(Head::new().title(..))`, bukan `<Head>` di client.

### UI tugas — pemadatan tabel, filter, dan aksi (14 Des)

Berkas: `resources/js/pages/Products/Tasks.vue`, `resources/js/pages/Tasks/Index.vue`,
`resources/js/components/tasks/{TaskFilterBar.vue,filters.ts}`, `resources/js/pages/Products/Index.vue`.

- **Tabel dipadatkan**: kolom Produk/Modul/Tipe tidak lagi jadi tiga kolom — jadi pill kecil di bawah Judul.
- **Tampilan tree**: `taskTree` menyusun parent → child dari `parent_external_id`, anak diindentasi; kolom
  Parent tetap ada dan bisa diklik untuk membuka detail parent.
- **Warna badge status** meniru `task-mgr-mgr` (REPORTED abu, IN_DEV biru, DEV_DONE ungu, QA_IN_PROGRESS
  amber, QA_DONE kuning, QC_IN_PROGRESS cyan, QC_DONE hijau, HOLD oranye, DELETED merah).
- **DELETED** selalu ada di dropdown Status Filter: di `/tasks` selalu ditambahkan server-side di
  `filter_options` (walau belum ada barisnya), di `/products/{code}/tasks` ditambahkan di `barOptions`.
- **Filter tersimpan** di localStorage (product, status, assignee, q, tanggal, sort, quick filter) dan
  **langsung diterapkan saat halaman dibuka** (URL-mode memanggil `apply()` setelah restore).
- **Quick Filter** lewat tombol "Lanjutan": *Butuh Development* (REPORTED/IN_DEV/HOLD), *Selesai Dev*
  (DEV_DONE/QA_*/QC_*), *Butuh FU* (HOLD atau `blocked`). Pencocokan status case-insensitive
  (`resolveQuickFilterStatuses`).
- **Batch sync**: checkbox per baris + "Sinkronkan ulang (N)" → `POST /products/batch-sync` (validasi
  `BatchSyncInput`, policy `products.manage`).
- **Panel detail**: semua field `tasks_cache` termasuk blocked + link "Buka di TaskManager"
  (`https://taskmanager.apps.sismedika.com/tasks/{external_id}`) dan tombol Ambil / Dev Done / Worklog.
- Kolom baru `tasks_cache`: `blocked` (flag manual, tidak ditimpa sync), `parent_external_id`, `is_subtask`.

**Belum jalan:** tombol Worklog memanggil `/api/worklog` (endpoint scrape belum ada) — lihat "Langkah berikutnya" 2.

### Aksi tulis TaskMgr via outbox (14 Des sore)

Berkas: `database/migrations/2026_12_14_143000_create_integration_outbox_table.rs`,
`database/migrations/2026_12_14_220000_create_task_assignment_history_table.rs`,
`src/models/integration_outbox.rs`, `src/models/task_assignment_history.rs`,
`src/actions/task_actions.rs`, `src/http/handlers/{products,tasks}.rs`,
`src/routes/web.rs`, `tests/task_actions.rs`.

- **`integration_outbox`**: tabel antrean keluar umum (`system`, `event_type`, `entity_type`, `entity_id`,
  `payload`, `status`, `attempts`, `last_error`, `next_attempt_at`, `sent_at`). Worker `SendTaskActionJob`
  (queue `sync`, retry 3× dengan backoff 30s/2m/10m) memproses antrean.
- **Take / Dev Done**: POST ke `/tasks/{id}/take` dan `/tasks/{id}/dev-done` (Authenticate).
  - Take: `REPORTED` (klaim baru), `IN_DEV` (takeover/reassign), `HOLD` — sesuai perilaku TaskMgr.
  - Dev Done: hanya oleh pengambil task atau Lead, status `IN_DEV`/`DEV_DONE`.
  - Response: Redirect + flash (success/error), tidak alert. UI menampilkan badge "Menunggu TaskMgr" / "Gagal dikirim".
- **`task_assignment_history`**: mencatat riwayat penugasan untuk KPI.
  - `action`: `taken` | `dev_done` (nanti: `reassigned`, `released`, `hold`, `unhold`).
  - `previous_assignee_id`, `new_assignee_id` diisi dari respons TaskMgr.
  - `meta.status_after` menyimpan status TaskMgr pasca-aksi.
- **Authorization** memakai `spatie-laravel-permission` (role `anggota`/`lead`).
- Tes 7 skenario baru di `tests/task_actions.rs` (guest blocked, queueing, takeover, delivery success/fail).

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
    cargo test                       # hasil terakhir (14 Des): 55 tes, semua lulus
    npm run types:check              # vue-tsc, bersih
    npm run check                    # vp check (format + lint type-aware), bersih
    npm run build                    # lulus
    cargo clippy --all-targets       # 14 Des: tanpa peringatan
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

1. **Worklog** — TaskMgr tidak punya API worklog; penulisan hanya lewat form web `POST /tasks/:id/worklogs`
   dengan cookie sesi + `X-CSRF-Token`. Perlu keputusan:
   - Opsi A: Simpan cookie TaskMgr di sesi user (browser), proxy via backend `/api/worklog` (scrape)
   - Opsi B: Jalankan proxy terpisah seperti `task-mgr-mgr/task-viewer` (Node/Express)
   Rujukan implementasi: `task-mgr-mgr/task-viewer/server/routes/worklog.js`
   (body `taskId`, `description`, `date`, `hours`; form-urlencoded; response HTML redirect).
   UI sudah siap (tombol Worklog di detail panel); butuh form inline + endpoint.
2. **S3 — Plan POA inline + ekspor TSV** (tidak tergantung TaskMgr hidup)
   - Kolom per task: `poa_date`, `poa_hours`, `target_done_date` (kode, bukan nama master)
   - Simpan di tabel baru `plan_items` (rujuk task via `external_refs` → `tasks_cache`)
   - Inline edit di detail panel; validasi jam vs kapasitas harian
   - Ekspor TSV format §5.11 overview (kode product/module/type/status, bukan nama)
3. **S4–S6** — Support capture (ticket masuk), Evidence/Notes (bukti/komentar), Assessments (penilaian)
   - Semua local-first, nanti disinkronkan via `integration_outbox` (`event_type: support.created`, `evidence.verified`, dll.)
4. **S7–S10** — Backfill historis, Periode KPI (lock/rollback), Ekspor KPI (rollup), Cutover
5. Setelah S4–S6 hidup, kerjakan sisa P1 integrasi (`design/integration-architecture.md` §8): `api_clients` +
   endpoint baca `/api/v1/*`, `integration_outbox` + satu konsumen webhook nyata.

Utang teknis yang diketahui: filter blocker/sprint menunggu tabel tag. Kolom `parent_external_id` + `is_subtask`
sudah ada di `tasks_cache` (14 Des) dan dipakai untuk tampilan tree di frontend.

Aturan yang harus dipegang saat mengerjakan slice berikutnya: tidak ada task/nomor task lokal, layar tidak
memanggil TaskMgr saat request, nama master disimpan sebagai kode, dan rujukan sistem lain lewat
`external_refs` (`design/integration-architecture.md` §2).

Catatan: berkas ini adalah entrypoint status. Bila ada dokumen yang bertentangan, `integration-architecture.md`
(batas sistem), overview, dan rencana eksekusi yang menang; perbarui berkas ini agar tidak menjadi sumber
usang.
