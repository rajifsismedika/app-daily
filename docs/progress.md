# Progress & Resume State — Aplikasi KPI Tim Developer

Entrypoint untuk melanjutkan pekerjaan tanpa riwayat chat. Baca ini dulu, lalu dokumen rujukan yang
disebut. Otoritas: [`kpi-app-overview.md`](design/kpi-app-overview.md) (keputusan & fitur) →
[`integration-architecture.md`](design/integration-architecture.md) (batas sistem & kepemilikan data) →
[`kpi-app-execution-plan.md`](design/kpi-app-execution-plan.md) (skema, aturan, slice) → berkas ini
(status).

Terakhir diperbarui: 24 Des 2026.

## Status sekarang

Fase: **Day-1**, S0–S2c + **S3 (Plan POA + ekspor TSV)** + **S4 Worklog (backend + UI)** +
**S5 Support (backend + UI)** + **AI Task Builder** + **KPI App Notes (S6 backend + UI)** + **S7 Penilaian** + **S8 Backfill** + **S9 Ekspor periode & kunci** + **S10 Cutover Day-1** selesai, termasuk P0 arsitektur integrasi,
**F1 manajemen peran**, **penyempurnaan UI tugas (14 Des)**, dan **aksi tulis TaskMgr via outbox**.
Berikutnya: **AI Assistant Platform — Phase 0 (Background Job)** (satu-satunya slice READY; S10 sudah DONE).

Posisi yang mengikat sekarang: TaskMgr tetap sistem pencatat task; aplikasi ini workspace harian + lapisan
data KPI, bukan task manager kedua. Tidak ada task/nomor task lokal, rujukan ke sistem lain lewat
`external_refs` (detail: `integration-architecture.md`). Aturan lama "tidak boleh ada panggilan eksternal saat
request" sudah dihapus: bacaan layar tetap dari salinan lokal, tetapi tulisan ke TaskMgr dicoba langsung saat
request; bila TaskMgr tidak dapat dihubungi, baris `integration_outbox` tetap `pending` dan job mencoba ulang.

| Slice | Isi | Status |
| --- | --- | --- |
| S0 | Fondasi: PostgreSQL, migrasi awal, layout + navigasi, konfigurasi TaskMgr | DONE |
| S1 | Login TaskMgr + fallback + identitas karyawan | DONE |
| F1 | Manajemen peran (Anggota/Lead) + halaman Karyawan | DONE |
| S2 | Halaman Produk + sinkronisasi task | DONE |
| S2b | Halaman Task lintas produk (`/tasks`) — filter server-side + ekspor TSV | DONE |
| S2c | Tarik daftar karyawan dari TaskMgr → direktori lokal | DONE |
| S3 | Plan POA inline + ekspor weekly plan TSV | DONE |
| S4a | Worklog backend: `worklog_entries`, sesi web TaskMgr, outbox + job taksonomi error | DONE |
| S4b | Worklog UI: form inline + halaman status kirim + flush setelah login | DONE |
| S5a | Support backend: `support_captures`, create-task client, capture→task+worklog+plan transaksional | DONE |
| S5b | Support UI: form "Catat Support" + daftar capture | DONE |
| AI | AI Task Builder: `/ai/settings` (config + test koneksi), `/ai/tasks` (generate → edit → approve → outbox → job ke TaskMgr), mirror modul (`modules`) | DONE |
| S6 | Catatan (training/documentation/sharing/code_review/process_improvement), bukti (file/link), audit_events, draft→submitted→verified/rejected, backfill | DONE |
| S7 | Penilaian atasan (team_communication/stakeholder), upsert per periode, Lead only create/update/delete | DONE |
| S8 | Backfill Lead-only: `/backfill` (plan, worklog, assessment; catatan lewat `/notes/backfill`), semua entri bertanda `backfilled_at` + `backfilled_by_employee_id` | DONE |
| F2-Cuti | Cuti + tanda tangan Documenso: rencana realisasi `design/leave-plan.md` (slice L0–L6). **C1 (profil + draf + daftar, `/leave`) DONE 24 Des**: migrasi `employee_profiles`/`leave_requests`/`leave_handover_tasks`, izin `leave.request`/`leave.manage` (butuh `roles:sync`), atasan otomatis dari `team_members`, total hari = hari kerja Sen–Jum, `tests/leave_http.rs`. **C2 (PDF) DONE 24 Des**: `actions/leave_document.rs` mengisi `Form Cuti.xlsx` lewat patch XML (gambar/frame tanda tangan tetap) lalu `soffice` → PDF A4 2 halaman; `GET /leave/{id}/document` (pratinjau/unduh), `POST /leave/{id}/confirm` (kunci draf, snapshot profil, status `confirmed`); env `LEAVE_TEMPLATE_PATH`, `LEAVE_STORAGE_DIR`; `tests/leave_document.rs`. **C3 (kirim ke Documenso) DONE 24 Des**: `integration/signing/` (trait `SigningProvider` + klien Documenso), `actions/leave_signing.rs` (`queue_send` → outbox `leave.submitted` + `SubmitLeaveJob` → `deliver`; envelope dicari lewat `external_refs`, retry tidak membuat envelope ganda), tabel `leave_signers`, `POST /leave/{id}/send`; penanda tangan berurutan pemohon → pengganti → atasan, Documenso mengirim email tiap giliran (`distributionMethod: EMAIL`); tautan hanya tampil ke pemohon; `tests/leave_signing.rs`. **C4 (sinkron status) DONE 27 Des**: `leave:reconcile` (dijadwalkan tiap 15 menit), `POST /api/v1/webhooks/documenso` (secret `X-Documenso-Secret`, hanya memicu `ReconcileLeaveJob`), PDF bertanda tangan diunduh ke `LEAVE_STORAGE_DIR`, status `completed`/`declined`/`cancelled`; panduan deploy di `docs/deploy.md` §10. Berikutnya L6 (deploy + uji satu pengajuan nyata di produksi); webhook secret belum | IN PROGRESS |
| **AI-P0** | **AI Assistant Platform — Phase 0: Background Job untuk Generate Tasks** | **READY** |
| S9 | Ekspor periode (CSV + JSON, ringkasan per orang, indeks bukti, legenda) + kunci periode (`periods`, `export_runs`, `ensure_period_open`); xlsx menyusul | DONE |
| S10 | Cutover Day-1: halaman Lead-only `/cutover` (checklist 9 item dari DB + panduan tim), perintah `kpi:cutover`, `docs/design/day1-cutover-guide.md`, tes offline `tests/offline_cutover.rs` | DONE |

## Otorisasi berbasis izin + halaman Peran & Izin — SELESAI 24 Des

- **Bug yang diperbaiki:** policy memakai `users.level` (senioritas junior/senior/lead) sebagai pengganti peran,
  sehingga staf ber-role `anggota` yang level-nya `lead` bisa membaca semua catatan dan memverifikasi/menolak
  catatannya sendiri (dan catatan orang lain). Semua cek `level == "lead"` diganti cek permission/role:
  `NotePolicy::view` → `team.view`; `NotePolicy::verify` (verify + reject) → `evidence.verify`;
  `AssessmentPolicy` → `team.view` / `reviews.manage`; `PeriodPolicy::manage` → `periods.manage`;
  `BackfillPolicy::manage` → `backfill.manage`; `notes::audit_events` → `audit.view`;
  `notes::backfill_note` → `notes.backfill`; filter karyawan halaman Penilaian tidak lagi memakai `level = 'anggota'`.
  Lead boleh memverifikasi catatannya sendiri (tidak ada guard self-review) — keputusan produk.
- Permission baru untuk Lead: `audit.view`, `backfill.manage`, `notes.backfill`, `roles.manage`
  (`AppRole::permissions` di `src/actions/roles.rs`). Database lama butuh `laravel roles:sync` sekali.
- **Halaman `/roles` ("Peran & Izin")**: `src/http/handlers/roles.rs` + `resources/js/pages/Roles/Index.vue`,
  dikunci permission `roles.manage`. GET menampilkan matriks peran × izin; `PUT /roles/{role}` dengan
  `permissions[]` mengganti seluruh izin peran (`actions::roles::sync_role_permissions`), menolak izin tak dikenal,
  menolak perubahan yang mencabut `roles.manage` dari peran si pelaku (tidak bisa mengunci diri), dan mencatat
  `audit_events` (`action = sync_permissions`, `target_type = role`).
- `sync_roles_and_permissions()` dipecah: `ensure_roles_and_permissions()` (hanya membuat baris yang belum ada,
  dipakai halaman Karyawan dan `users:role`) vs `sync_roles_and_permissions()` (reset izin peran ke definisi
  `AppRole` — hanya `roles:sync`/seeder; menimpa hasil edit matriks).
- Navigasi (`AppLayout.vue`) sekarang per-permission, bukan peran: grup admin tampil bila minimal satu tautannya
  diizinkan (`reviews.manage`, `backfill.manage`, `periods.manage`, `products.manage`, `employees.manage`,
  `roles.manage`).
- Tes: `tests/roles_http.rs` (5), tambahan regresi di `tests/notes_http.rs` (10 total).

## Perbaikan fitur Edit Worklog — 24 Des

- Rute `worklogs` memakai parameter `{worklog}`, sedangkan handler menerima model `WorklogEntry` yang
  dicari lewat parameter `{worklog_entry}` → GET `/worklogs/{id}/edit`, PUT `/worklogs/{id}`, dan
  POST `/worklogs/{id}/resolve` semuanya 500 ("route has no `worklog_entry` parameter"). Parameter rute
  diganti ke `{worklog_entry}` (URL tidak berubah).
- `update_description` (`src/actions/worklog.rs`): edit deskripsi entri `queued` sekarang juga menghitung
  ulang `idempotency_key` (aturan sama dengan `queue_entry`, bentrok dengan entri lain ditolak sebagai error
  validasi `description`) dan memperbarui `payload.description` baris `integration_outbox` yang masih
  `pending`. Sebelumnya hanya kolom `description` yang berubah.
- `Worklogs/Index.vue`: tautan Edit hanya muncul untuk entri milik sendiri yang masih `queued`.
- Tes: `tests/worklogs_http.rs` 15 → 17 (4 tes resolve yang tadinya gagal ikut hijau).

## Deskripsi task berformat Markdown — 24 Des

- `components/ui/MarkdownText.vue` + `markdown.ts`: `marked` (GFM, `breaks`) lalu `DOMPurify` (script/event handler/`javascript:` dibuang; link selalu `target=_blank rel=noopener noreferrer`; hanya checkbox task-list read-only yang boleh).
- Dipakai di detail task (`Tasks/Index.vue`, `Products/Tasks.vue`) dan preview proposal AI Task (`Ai/Tasks.vue`; klik untuk edit markdown mentah, klik link tidak masuk mode edit). `linkify.ts` dihapus (autolink ditangani GFM).
- Prompt AI Task (`integration/ai/prompt.rs`) + schema (`actions/ai.rs`): field `description` berformat Markdown (ringkasan, `## Ruang lingkup`, `## Kriteria penerimaan` checklist, `## Edge case`); amplop respons tetap JSON polos.
- Deskripsi yang dikirim ke TaskMgr tetap string mentah (simbol `##`/`-` tampil apa adanya di TaskMgr — keputusan produk).
- Dependency baru: `marked`, `dompurify`. Belum ada Vitest di proyek; sanitasi dicek manual dengan jsdom (di luar repo).

## Claim task lewat sesi web user — 24 Des

- Bug: `POST /api/v1/tasks/{id}/take` (token service account `rajif`) mengabaikan `actorUserID`; setiap Claim jatuh ke
  pemilik token, bukan user yang login (terlihat di `task_assignment_events`: `taken_by` kosong → rajif).
- Perbaikan: `task.taken` kini dikirim lewat sesi web TaskMgr milik user (`POST /tasks/{id}/take`, tombol "Claim" di UI
  TaskMgr), sama seperti Ambil Alih / Dev Done / Tugaskan. `TakeoverGateway::post_take`; `deliver_takeover` dipakai
  bersama dengan `Lane::{Take, TakeOver}`. Tanpa sesi → gagal dengan pesan login ulang, tidak ada fallback ke service
  account. Mirror langsung `IN_DEV` + `taken_by` = user.
- `take_task` / `dev_done_task` / `post_write` (API token) dihapus. Task yang sudah terlanjur jatuh ke `rajif` harus
  dipindah manual lewat Tugaskan.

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

### Aksi tulis inline-first + detail refresh mirror (23 Des — rilis `1512c31`)

- `src/actions/task_actions.rs`: `perform_task_action` mencatat baris outbox dulu lalu mencoba kirim ke TaskMgr
  langsung di request. Sukses → outbox `sent` + mirror segar + flash sukses, tanpa job. TaskMgr tidak
  terjangkau/timeout → outbox `pending` + `next_attempt_at`, dispatch `SendTaskActionJob`, flash error
  "dicoba ulang otomatis". Ditolak (4xx / pesan tolak) atau sesi web kedaluwarsa → outbox `failed` tanpa retry,
  tanpa job, pesan error langsung. `SendTaskActionJob` hanya `Err` untuk unreachable, jadi penolakan tidak
  memutar ulang antrean. Handler `tasks.rs` + `products.rs` menyuntik `Section<TaskMgr>`;
  `src/integration/taskmgr/actions.rs` memakai `TaskWriteOutcome` (10 dtk timeout untuk take/dev-done/assign).
- `detail()` (`GET /tasks/{id}/detail`): saat fetch live berhasil, `upsert_tasks(vec![task])` best-effort
  menyegarkan baris `tasks_cache` (status, assignee, timestamp tahap, `synced_at`) sekaligus mencatat perubahan
  assignee; path cache fallback / 404 tidak menulis. Jadi status task segar tanpa menunggu sync produk penuh.
- Aturan "tidak boleh ada panggilan eksternal saat request" dihapus dari AGENTS.md + docs desain + skill
  `kpi-app-conventions`; diganti: bacaan layar tetap dari salinan lokal, tulisan dicoba langsung lalu jatuh ke
  outbox + job bila tidak terjangkau.
- Tes: `tests/task_actions.rs` (25), `tests/tasks.rs` (27). Suite penuh `cargo test -q` hijau.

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
    cargo test                       # hasil terakhir (16 Des): 179 lulus, 0 gagal (3 known failures dari 15 Des sudah diperbaiki)
    npm run types:check              # vue-tsc, bersih
    npm run check                    # vp check (format + lint type-aware), bersih
    npm run build                    # lulus
    cargo clippy --all-targets       # 16 Des: 19 peringatan pre-existing di file tidak terkait; 0 di file yang disentuh slice ini
    npm run dev                      # server 8000 + queue + vite 5173

### Known failures — sudah 0 (diperbaiki 16 Des)

Tiga merah lama di `tests/tasks.rs` sudah ditutup 16 Des:

- `the_reported_date_range_is_inclusive` — bug nyata di `apply_filters` (`src/http/handlers/tasks.rs`):
  batas `reported_to` dibandingkan dengan `day_start(to)` (00:00 hari itu) sehingga task siang hari terbuang.
  Sekarang memakai batas eksklusif `day_start(to.tomorrow())`, sama seperti jalur SQL ekspor.
- `child_tasks_appear_under_parent_in_tree` dan `clicking_parent_column_opens_parent_detail` — asersi test
  mengasumsikan urutan tree, padahal server mengirim flat list urut `created_at` desc (tree dihitung di
  computed frontend). Asersi disesuaikan ke urutan server (anak lebih dulu).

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

### S3 — Plan POA + ekspor weekly plan (15 Des)

Berkas: `database/migrations/2026_12_15_090000_create_plan_items_table.rs`, `src/models/plan_item.rs`,
`src/actions/plan.rs`, `src/http/handlers/plans.rs`, `src/routes/web.rs`,
`resources/js/pages/Plans/Index.vue`, `resources/js/layouts/AppLayout.vue`, `tests/plans.rs`, `tests/plans_http.rs`.

- **Halaman `/plans`** — pemilih minggu di query `?week=YYYY-MM-DD` (server menormalkan ke Senin), Lead bisa pilih
  karyawan lewat `?employee=`. Tabel editable inline (judul, produk, tanggal eksekusi, prioritas, status, blocker,
  tanggal selesai), form tambah baris, hapus per baris, tombol **Carry over dari minggu lalu**, blok read-only
  **Selesai tak terencana**, dan tautan **Ekspor TSV**. Menu `Plan` di sidebar untuk semua user.
- **`plan_items`** menyimpan kode (`high/medium/low`, `not_started/in_progress/blocked/done/declined`), bukan label;
  rujukan task tetap lewat `external_refs` (tidak ada kolom task).
- **`src/actions/plan.rs`**: `week_start` (satu-satunya normalisasi Senin), `create_item`/`update_item` (validasi
  kode, `first_planned` = histori dan tidak dihitung ulang saat edit), `carry_over` (idempoten; dedup per
  `(product_code, title)` karena rujukan task tidak ada di kolom; `exec_date`/`done_date` dikosongkan),
  `unplanned_done` (baca `tasks_cache` yang `dev_done_at`-nya di minggu itu dan belum masuk plan),
  `weekly_plan_tsv`.
- **Ekspor TSV** mengikuti aturan §4.6: header 11 kolom (`Project, Task, Execution Date, Priority, Is AdHoc,
  Carry Over, First Planned, Blocker / Issue, Status, Done Date, PIC`), nama berkas `weekly-plan_<Senin>.tsv`,
  `Y`/`N` untuk flag, `Done Date` hanya bila di dalam minggu, tab/newline dibersihkan, baris tak terencana
  memakai `Not planned`/`Done`. **Priority/Status diekspor sebagai label legacy** (`High`, `In Progress`, …),
  bukan kode — sumber label: `task-mgr-mgr/task-viewer/src/WeeklyPlanPage.vue`.
- **Otorisasi**: anggota hanya melihat/mengubah barisnya sendiri (baris orang lain → 404, termasuk mengirim
  `employee_id` orang lain saat create); Lead butuh permission `plans.manage`.
- Tes: 4 tes aksi (`tests/plans.rs`) + 10 tes HTTP (`tests/plans_http.rs`) — guest diblokir, scope anggota,
  create untuk orang lain oleh Lead, kode invalid tidak menulis DB, create/update/delete, carry-over idempoten,
  header/filename ekspor.

Catatan: halaman belum diuji di browser sungguhan (butuh login TaskMgr); resolusi komponen Inertia tertutup tes
fitur, `npm run types:check` + `npm run check` bersih.

### Recon S4 Worklog (15 Des) — Opsi A layak

- **Login API tidak memberi cookie.** `POST /api/v1/auth/login` (dipakai `authenticate.rs:32`) hanya mengembalikan
  JWT. Cookie web berasal dari login form **kedua**: `POST {base}/auth/login` (urlencoded `username`+`password`,
  tanpa CSRF) → `Set-Cookie: taskmgn_session` + `taskmgn_csrf` (~24 jam). Rujukan
  `task-mgr-mgr/task-viewer/server/auth.js:42-57`, `routes/worklog.js:35-47`.
- **CSRF double-submit** — nilai cookie `taskmgn_csrf` dikirim sebagai header `X-CSRF-Token`; tidak perlu scrape
  halaman (`worklog.js:43-44,57`).
- **Sesi server tidak terbaca dari job.** `SESSION_DRIVER=database` (tabel `sessions`) hanya untuk request, jadi
  cookie+csrf per user disimpan **terenkripsi di cache** `taskmgr:web_session:{user_id}` (TTL ≈ 24 jam) — `cache::`
  sudah terbukti dipakai dari handler *dan* job (`authenticate.rs:63-68`), enkripsi lewat
  `crypt::encrypt_string`/`decrypt_string`.
- `session.rs:52` menyimpan `session.put("taskmgr_token", ..)` yang **tidak pernah dibaca** (write-only); kandidat
  dibersihkan saat S4.
- **Outbox belum bisa membawa worklog apa adanya.** `deliver_task_action` hanya membaca
  `payload["external_id"]`/`["actor_user_id"]` + service token (`task_actions.rs:37-44`), dan me-retry **semua**
  error 3× (`task_actions.rs:66-87`) — padahal aturan §4: login-page/401 → tetap `queued` tanpa retry,
  timeout/5xx setelah kirim → `needs_check` tanpa retry otomatis.
- **Klien HTTP cukup:** `client::post(..).header("Cookie", ..).header("X-CSRF-Token", ..).form([..])` dengan
  redirect policy `none`; `reqwest` sudah di-re-export → **tanpa dependency baru**.
- **Belum ada tabel `worklog_entries`** + `idempotency_key` (schema `execution-plan.md:89-91`); dibuat di S4.
- Sisa risiko: semantik sesi/kedaluwarsa TaskMgr disimpulkan dari `task-viewer`, bukan sumber TaskMgr → butuh satu
  smoke test hidup.

### S4 tahap 1 — Worklog backend (15 Des)

Berkas: `database/migrations/2026_12_15_100000_create_worklog_entries_table.rs`, `src/models/worklog_entry.rs`,
`src/integration/taskmgr/web_session.rs`, `src/actions/worklog.rs`, `src/http/handlers/session.rs`,
`tests/worklog.rs` (+ penyesuaian `tests/auth.rs`).

- **`worklog_entries`** — `employee_id`, `work_date`, `hours` numeric(4,2), `description`, `idempotency_key` unik,
  `status` (`queued`/`sending`/`sent`/`needs_check`/`already_exists`/`cancelled`), `attempts`, `last_error`,
  `sent_at`, `resolved_by_employee_id`, `resolved_at`. Index: (`employee_id`,`work_date`), `status`, unique
  `idempotency_key`. Rujukan task tetap di `external_refs` (`entity_type = worklog_entry`).
- **`src/integration/taskmgr/web_session.rs`** — login web TaskMgr (`POST {base}/auth/login`, urlencoded, tanpa
  CSRF) → `WebSession { cookie, csrf, expires_at }`; `POST /tasks/{id}/worklogs` dengan header `Cookie` +
  `X-CSRF-Token` dan body `taskId`/`description`/`date`/`hours`. Semua bentuk respons tetap di folder ini, di
  balik trait `WorklogGateway` (impl nyata + fake untuk tes). Tanpa dependency baru.
- **`src/actions/worklog.rs`** — sesi web per user disimpan **terenkripsi** di cache `taskmgr:web_session:{id}`
  (TTL ≈24 jam; bisa dibaca job, tidak bisa dibaca dari sesi server); `queue_entry` menulis `worklog_entries` +
  `integration_outbox` (`event_type worklog.sent`) + `external_refs` dalam **satu transaksi**, idempotency key =
  hash(employee, task, tanggal, jam, deskripsi ternormalisasi) — kiriman duplikat mengembalikan baris lama, bukan
  baris baru.
- **`SendWorklogJob`** (queue `sync`, backoff 30s/2m/10m) menerapkan taksonomi §4: `Sent` → entry + outbox
  `sent`; `SessionExpired` (redirect ke halaman login / 401 / tidak ada sesi di cache) → entry tetap `queued`,
  `attempts` tidak naik, sesi dihapus, pesan "login ulang"; `Rejected` (4xx jelas) → retry; `NeedsCheck`
  (timeout/5xx setelah kirim) → `needs_check` tanpa retry otomatis; `Unreachable` (koneksi gagal) → retry.
- **Login** (`session.rs`) — setelah login API TaskMgr sukses, sesi web diambil best-effort lalu disimpan; kalau
  gagal user tetap masuk (mode terbatas), login tidak pernah diblokir. Logout menghapus sesi web tersimpan.
- Tes: 8 skenario di `tests/worklog.rs` (queue transaksional, duplikat idempoten, kirim sukses, sesi kedaluwarsa
  tetap `queued`, timeout/5xx → `needs_check`, koneksi gagal → retry, cookie+csrf benar-benar diteruskan ke
  gateway). Total suite 84 tes.

**Belum ada (S4 tahap 2):** form worklog inline di panel detail task, halaman status kirim + tombol
"Sudah ada"/"Kirim ulang" untuk `needs_check`, dan pemicu flush antrean setelah login berhasil. Uji jaringan nyata
ke TaskMgr juga belum dilakukan (dipimpin user).

### S4 tahap 2 — Worklog UI + flush otomatis (15 Des)

Berkas: `src/http/handlers/worklogs.rs`, `src/actions/worklog.rs` (tambahan), `src/models/worklog_entry.rs`
(policy), `src/routes/web.rs`, `src/http/handlers/session.rs`, `resources/js/components/worklogs/WorklogPanel.vue`,
`resources/js/pages/Worklogs/Index.vue`, `resources/js/layouts/AppLayout.vue`, `tests/worklogs_http.rs`.

- **Form worklog inline** — tombol Worklog di panel detail task (`Tasks/Index.vue` + `Products/Tasks.vue`)
  membuka `WorklogPanel`: `description` (textarea), `work_date` (default hari ini), `hours` (number, 0.25–24,
  step 0.25). Tombol kirim dinonaktifkan bila sesi TaskMgr tidak ada (hint "Login ulang"). Kirim lewat
  `POST /tasks/{id}/worklogs` → `worklogs::store` (validasi jam >0 ≤24, tanggal tidak masa depan, deskripsi
  tidak kosong). Duplikat (idempotency key sama) tidak menambah baris baru, flash "Sudah ada antrean".
- **Halaman `/worklogs`** (`Worklogs/Index.vue`) — tabel ringkas (tanggal, task, jam, deskripsi, status,
  percobaan, error). Filter status; Lead punya filter karyawan. Badge status: **Menunggu TaskMgr** (`queued`),
  **Terkirim** (`sent`), **Perlu dicek** (`needs_check`). Aksi per baris: **Sudah ada** (→ `already_exists` +
  `resolved_by`/`resolved_at`), **Kirim ulang** (hanya `needs_check`/`queued` → kembali `queued`, dispatch
  ulang). Tombol **Kirim semua antrean** (`POST /worklogs/flush`) mengirim ≤20 entri tertua `queued` milik
  user login.
- **Flush otomatis setelah login** — `session::login` memanggil `flush_after_login` (sama bound ≤20) setelah
  sesi web TaskMgr tersimpan. Kalau gagal dispatch, login tetap sukses (tidak memblokir user).
- **Policy** (`WorklogEntryPolicy::resolve`) — hanya pemilik entry boleh resolve; anggota tidak bisa
  menyentuh entry orang lain (404); Lead melihat semua.
- **Tes** (`tests/worklogs_http.rs`): 15 skenario — guest diblokir, owner submit → 1 entry + 1 outbox,
  validasi jam/tanggal/deskripsi menolak tanpa menulis, anggota 404 untuk entry orang lain, Lead filter
  karyawan, resolve `already_exists` set status+resolved_by+resolved_at, `resend` re-queue `needs_check`,
  flush bound ke user, login flush dispatch + login tetap sukses saat flush gagal. Total suite 99 tes.

### Fitur tambahan: Tambah ke Plan dari panel task (15 Des)

Berkas: `src/http/handlers/plans.rs` (handler `store_from_task`), `src/routes/web.rs`,
`resources/js/components/tasks/AddToPlanModal.vue`, `resources/js/pages/Tasks/Index.vue`,
`resources/js/pages/Products/Tasks.vue`, `tests/plans_http.rs` (+5 tes).

- **Endpoint** `POST /plans/from-task/{task_external_id}` — bikin plan item dari task:
  - Cari task via `external_id` di `tasks_cache`
  - Cek duplikat via `external_refs` (task + minggu sama) → 409 + item existing
  - Bikin `plan_items`: `product_code`/`title` dari task, `exec_date`/`priority`/`week` dari form,
    `origin=planned`, link `external_refs` ke task dengan `meta.source=from_task`
- **UI**: tombol "Tambah ke Plan" (+) di samping Worklog di panel detail task → modal kecil
  (minggu default Senin ini, exec_date default besok, priority default medium) → submit → toast
  "Ditambahkan ke plan minggu {Senin}" / 409 toast "Task sudah ada di plan minggu itu" + link
- **Policy**: anggota hanya untuk task sendiri (404 kalau task orang lain); Lead bisa spesifikasikan
  `employee_id` di form untuk buatkan plan orang lain
- **Tes** (`tests/plans_http.rs` +5): owner create + link refs, duplikat 409, anggota 404 task orang lain,
  Lead create untuk orang lain, validasi priority/week tolak input invalid

### S5 tahap 1 — Support capture backend (15 Des)

Berkas: `database/migrations/..._create_support_captures_table.rs`, `src/models/support_capture.rs`,
`src/integration/taskmgr/task_creator.rs`, `src/actions/support.rs`, `tests/support.rs`.

- **`support_captures`** — `employee_id`, `product_code`, `module_code` (nullable), `problem`, `source`
  (`chat_group/pm/qa/client`), `hours` numeric(4,2), `work_date`, `reported_by`, `correlation_id` unik,
  `plan_item_id`, `status` (`draft/queued/published/failed`), `last_error`, `published_at`. Index
  (`employee_id`,`work_date`) dan `status`. Rujukan task lewat `external_refs` (`entity_type =
  support_capture`), tidak ada kolom task.
- **`src/integration/taskmgr/task_creator.rs`** — klien create-task TaskMgr di balik trait `TaskCreator`,
  mengirim `POST /api/v1/tasks` dengan field yang dikonfirmasi lewat OpenAPI (`isSupport`, `isAdHoc`,
  `adHocRaisedBy`, `adHocReason`, `preAssignedUserID`, `reportedAt`, `title`, `description`,
  `product_code`, `module_code`). Outcome: `Created(external_id)`, `Rejected(4xx detail)`,
  `Unreachable(koneksi)`, `Unknown(timeout/5xx setelah request mungkin terkirim)`. Semua DTO di folder
  itu, tes pakai fake impl.
- **`src/actions/support.rs::capture`** — satu transaksi: `support_captures` (status `queued`) +
  `plan_items` (via `plan::create_item`, `origin=support`, `is_adhoc=true`) +
  `integration_outbox` (`event_type support.published`) → dispatch `PublishSupportJob`.
  Kalau ada `existing_task_id`: lewati pembuatan task, link `external_refs` langsung, antre worklog,
  tandai `published`.
- **`PublishSupportJob`** (queue `sync`, backoff 30s/2m/10m): panggil `TaskCreator`, link
  `external_refs` untuk capture + plan item, antre worklog lewat `worklog::queue_entry` dengan
  `external_id` hasil create, tandai `published`. Gagal: `Rejected` → `failed` + `last_error` (catatan
  tidak hilang); `Unreachable` → retry; `Unknown` → `failed` tanpa retry (task mungkin sudah ada,
  butuh rekonsiliasi manusia).
- **Tes** (`tests/support.rs`): 8 skenario — capture membuat 1 `support_captures` + 1 `plan_items`
  (adhoc) + 1 outbox + dispatch job; job sukses → task dibuat + 2 external_refs + 1 worklog entry +
  capture `published`; `Rejected` → `failed` tanpa worklog; `Unreachable` → retry + tetap `queued`;
  `Unknown` → `failed` tanpa retry; `existing_task_id` skip create → link refs + antre worklog +
  `published`; korelasi/idempotensi tidak menduplikasi.

### S5b — Support UI: form "Catat Support" + daftar capture (15 Des)

Berkas: `src/http/handlers/supports.rs`, `src/routes/web.rs`, `src/models/mod.rs` (konstanta),
`resources/js/pages/Supports/Index.vue`, `resources/js/pages/Supports/Show.vue`,
`resources/js/components/supports/SupportFormModal.vue`, `resources/js/components/supports/support.ts`,
`resources/js/layouts/AppLayout.vue`, `tests/supports_http.rs`.

- **`GET /supports`** (`Supports/Index.vue`) — tabel ringkas (tanggal, produk, sumber, jam, status,
  aksi). Filter status; Lead punya filter karyawan. Badge status: `draft`/`queued`/`published`/`failed`.
  Tombol **Catat Support** buka modal.
- **`POST /supports`** — modal `SupportFormModal.vue`: `product_code` (wajib, produk ter-sync),
  `module_code` (opsional), `problem` (textarea), `source` (enum chat_group/pm/qa/client),
  `hours` (0.25–24, step 0.25), `work_date` (default hari ini, tidak masa depan), `reported_by`
  (opsional), `existing_task_id` (opsional, skip create task). Kirim lewat `support::capture` →
  transaksional bikin `support_captures` + `plan_items(origin=support)` + outbox + dispatch job.
  Flash "Dicatat, diproses di background". Duplikat korelasi → kembalikan baris existing.
- **`GET /supports/{id}`** (`Supports/Show.vue`) — detail capture, link ke plan item, worklog,
  task TaskMgr (kalau published), riwayat status dari `integration_outbox`.
- **Policy**: anggota hanya capture sendiri (404 orang lain); Lead lihat semua + filter karyawan.
- **Nav** "Support" di sidebar untuk semua user.
- **Tes** (`tests/supports_http.rs`): 14 skenario — guest diblokir, owner submit → 1 capture + 1
  plan item + 1 outbox + dispatch job; validasi tolak input invalid tanpa menulis; anggota 404
  capture orang lain; Lead filter karyawan; `existing_task_id` skip create → link refs + worklog +
  published; duplikat korelasi idempoten; detail page tampil link plan/worklog/task.

## AI Task Builder — SELESAI 16 Des

Fitur dari `~/www/task-mgr-mgr` (AI Task + Worklog AI) diadaptasi ke stack Rust + Inertia Vue.

- **Config AI** (`/ai/settings`, `Ai/Settings.vue`, `src/actions/ai.rs`, `src/integration/ai/`): per user
  `ai_configs` (`base_url`, `api_key_encrypted` via `crypt::encrypt_string`, `model`, `is_active`); tombol tes koneksi (stream SSE di-parse). Handler `GET/POST /ai/settings`, `POST /ai/test`.
- **Generate** (`/ai/tasks` → `POST /api/ai-tasks`): sinkron, memanggil provider AI dengan daftar
  produk + modul aktif dari mirror lokal, lalu mengembalikan `{ok, proposals[]}` — **tidak** menulis DB.
  Prompt memuat kode produk & modul dari mirror; parser (`parser.rs`) memvalidasi kode ada di mirror.
- **Edit + Approve** (`POST /api/ai-generations/approve`): user mengedit baris (judul, deskripsi,
  prioritas, severity, tipe, produk, modul, **assignee**), lalu approve → `actions/ai_generation.rs`
  menyimpan `ai_generations` (`proposals` = usulan asli, `approved_proposals` = hasil edit,
  `approval_status`) + baris `integration_outbox` (system=taskmgr, event=ai.task_created) +
  dispatch `ApproveAiTaskJob` per baris (retry/backoff 30s/2m/10m) yang membuat task di TaskMgr
  lalu upsert `tasks_cache` + `external_refs`. TaskMgr mati tidak membatalkan input user (outbox).
- **Assignee otomatis & manual**: AI mengusulkan assignee dari mirror `users` (`taskmgr_user_id`);
  reviewer bisa memilih/ubah assignee per baris di `/ai/tasks`. TaskMgr tidak menerapkan assignee
  saat create, jadi assignment dilakukan **panggilan kedua** `POST /api/v1/tasks/{id}/assignments`
  (mode `preassign`) setelah create sukses. Retry aman: `task_id` dipersistkan ke outbox sebelum
  assign; retry hanya menjalankan ulang assign tanpa duplikasi task.
- **Mirror modul**: `modules` (code, name, product_code, parent_code, level, is_active) dari
  `GET /api/v1/master/modules`; ditarik oleh tombol "Tarik daftar produk dari TaskMgr" (`/products/pull`
  menarik produk + modul) dan console baru `taskmgr:pull-master`. Produk tanpa modul aktif ditampilkan di
  kolom **Modul** pada `/products`.
- **Frontend**: semua panggilan API dari halaman AI memakai `fetch()` (bukan `router.post`, yang memicu
  error "Inertia requests must receive a valid Inertia response"); polling status approval per baris.
- **Tes** (`tests/ai.rs` 28, `tests/ai_generation.rs` 24 = 52): config, parser, generate sinkron + fakes,
  approve → outbox → job, validasi, policy owner-only. Verifikasi: `cargo test` 186 lulus / 0 gagal;
  `npm run types:check`, `npm run check` bersih.
- **Kode valid TaskMgr** (16 Des): prompt & parser & UI dropdown diselaraskan ke enum TaskMgr
  `RoutineTaskCreateRequest`: `typeCode` ∈ {ANALYSIS, BUG, FEATURE, IMPROVEMENT, SUBTASK},
  `severityCode` ∈ {LOW, MEDIUM, HIGH, CRITICAL}, `priorityCode` ∈ {URGENT, HIGH, NORMAL, LOW}.
  Kode lama (feature/bug/chore/..., P0–P4, critical/high/medium/low/info) diganti; error
  "unknown task type code" sebelumnya karena mismatch ini.

Catatan operasional: setelah migrasi, jalankan `cargo run -- taskmgr:pull-master` (atau tombol tarik di
`/products`) agar `modules` terisi — tanpa itu generate ditolak dengan pesan "Belum ada modul aktif…".

## Langkah berikutnya

Keputusan yang sudah diambil (15 Des):
- **Worklog = Opsi A** — cookie sesi TaskMgr disimpan di sesi server aplikasi, backend mem-proxy
  `POST /tasks/:id/worklogs` (tanpa service Node terpisah). Recon selesai 15 Des; backend tahap 1 sudah
  diimplementasikan (lihat bagian "S4 tahap 1 — Worklog backend").
- **S9 ekspor periode: CSV + JSON dulu**, `xlsx` menyusul. Tidak ada dependency Rust baru yang ditambahkan
  tanpa persetujuan eksplisit.
- **Uji "TaskMgr mati"** tidak dijalankan otomatis oleh agen; disimulasikan dengan fake client di tes, uji nyata
  dipimpin user.
- `.env.example` kini memuat placeholder `TASKMGR_BASE_URL`/`SERVICE_USER`/`SERVICE_PASSWORD`/`API_TOKEN`
  (`src/config/services.rs`); `.env` lokal sudah terisi base URL + service account.

1. **S6 — Catatan + bukti + verifikasi** (butuh S5 Support): CRUD catatan per jenis
   (training/documentation/sharing/code_review/process_improvement), unggah berkas/link, alur
   draft→submitted→verified/rejected dengan alasan; hanya verified masuk ringkasan. Uji: anggota
   mengajukan, lead menolak dengan alasan, anggota memperbaiki, lead memverifikasi; semua perubahan
   tercatat di `audit_events`.
2. ~~**S3 — Plan POA inline + ekspor TSV**~~ **SELESAI 15 Des** (lihat bagian "S3 — Plan POA + ekspor weekly plan").
   Catatan: daftar ini dulu menulis S3 sebagai kolom per task (`poa_date`, `poa_hours`, `target_done_date`);
   yang diimplementasikan mengikuti skema otoritatif `kpi-app-execution-plan.md` §3 — satu baris `plan_items`
   per item plan (minggu, karyawan, produk, judul, tanggal, prioritas, status, blocker, carry-over, origin),
   tanpa jam per task. Jam baru muncul di S4 (`worklog_entries`).
3. **S4 (Worklog) → S5 (Support) → S6 (Catatan + bukti)** — Worklog pakai Opsi A dengan cookie sesi TaskMgr
   di cache terenkripsi; taksonomi error §4 wajib (login/401 → `queued`, timeout/5xx → `needs_check`).
4. **S7–S10** — Penilaian, backfill, ekspor periode (**CSV + JSON dulu**, xlsx menyusul), cutover.
5. Setelah S4–S6 hidup, kerjakan sisa P1 integrasi (`design/integration-architecture.md` §8): `api_clients` +
   endpoint baca `/api/v1/*`, `integration_outbox` + satu konsumen webhook nyata.

Utang teknis yang diketahui: filter blocker/sprint menunggu tabel tag. Kolom `parent_external_id` + `is_subtask`
sudah ada di `tasks_cache` (14 Des) dan dipakai untuk tampilan tree di frontend.

Aturan yang harus dipegang saat mengerjakan slice berikutnya: tidak ada task/nomor task lokal, layar tidak
memanggil TaskMgr saat request, nama master disimpan sebagai kode, dan rujukan sistem lain lewat
`external_refs` (`design/integration-architecture.md` §2).

*Dokumen ini adalah entrypoint status. Bila ada dokumen yang bertentangan, `integration-architecture.md`
(batas sistem), overview, dan rencana eksekusi yang menang; perbarui berkas ini agar tidak menjadi sumber
usang.*

---

## AI-P0 — AI Assistant Platform: Phase 0 Background Job (Rencana)

> **Referensi desain:** [`ai-assistant-platform.md`](design/ai-assistant-platform.md) — arsitektur lengkap AI Assistant.

### Masalah
- `POST /api/ai-tasks` (generate tasks) **sync** memanggil LLM lokal
- Text panjang (>2000 token) butuh >300s → timeout route (300s) dan HTTP client (300s)
- UX buruk: user nunggu lama tanpa feedback

### Solusi: Background Job + Polling (Pola Sama Seperti Approve Flow)

**Migration (`ai_generations`):**
```sql
ALTER TABLE ai_generations ADD COLUMN status VARCHAR(32) NOT NULL DEFAULT 'generating';
-- status: generating | ready | failed
ALTER TABLE ai_generations ADD COLUMN proposals JSONB NOT NULL DEFAULT '[]';
ALTER TABLE ai_generations ADD COLUMN error TEXT;
```

**Job Baru:** `GenerateAiTasksJob` (di `src/jobs/` atau inline `#[job]`)
- Queue: `sync`
- Timeout: 10 menit (600s)
- Retry: 3× backoff 30s / 2m / 10m
- Input: `generation_id`, `user_id`, `text`, `product_codes`
- Output: update `ai_generations` (status=ready, proposals=[]) atau (status=failed, error=...)

**Handler Update:** `POST /api/ai-tasks` (`ai::generate_tasks_handler`)
1. Validasi input + cek config aktif
2. Create `AiGeneration` row: `status=generating`, `proposals=[]`
3. Dispatch `GenerateAiTasksJob`
4. Return `{generation_id, status: "generating"}`

**Frontend Polling:** `GET /api/ai-generations/{id}` (existing endpoint `ai::generation_status`)
- Poll setiap 2s hingga `status != generating`
- Tampilkan proposals saat `status=ready`
- Tampilkan error saat `status=failed`

**Verifikasi:**
- `cargo test` — test long text generation tidak timeout
- Manual: kirim text ~5000 token → job selesai <10 menit → polling return proposals

### Estimasi: 45-60 menit

### Blocker
Tidak ada. Pola sudah terbukti di `ApproveAiTaskJob` + polling approve.

---

*Catatan: Phase 0 ini adalah prasyarat untuk semua skill AI mendatang (Worklog from Commits, Lead Notes, Decision Log, dll) karena semua skill memakai pola background job yang sama.*

## Upgrade laravel-rust 0.4.0 → 0.7.0 — 28 Des 2026

- `Cargo.toml`: `laravel-rust` 0.4.0 → 0.7.0, fitur sama (`database-postgres`, `redis`, `sqs`); `Cargo.lock` disesuaikan (`cargo update -p laravel-rust`).
- Tidak ada perubahan API dari `docs/upgrade.md` (v0.5.0–v0.7.0) yang berlaku untuk repo ini: tidak ada `App {` literal, `queue::dispatch/bulk/chain`, `retry_on_lost_connection`, `RelationCount`, `isolation_lock_expires_at`, `distinct` rule, atau `S3Disk`/`Mail`/`Anthropic`/`Cloud` literal — tidak ada perbaikan sumber yang diperlukan.
- Verifikasi: `cargo check --tests` bersih; `cargo fmt` tidak menimpa sumber (diff hanya `Cargo.toml` + `Cargo.lock`); `cargo clippy --all-targets -q` bersih; `cargo test -q` = **371 lulus / 0 gagal / 1 diabaikan** (sama dengan baseline 0.4.0); `npm run types:check` bersih; `npm run check` (`vp check`) menunjukkan masalah format di 13 berkas yang sudah ada sebelumnya (termasuk di `worktrees/`, tidak disentuh).
- Commit (no push): `Cargo.toml` + `Cargo.lock` + `docs/progress.md`.
