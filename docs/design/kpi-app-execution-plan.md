# Aplikasi KPI Tim Developer — Rencana Eksekusi Day-1

Turunan dari `docs/design/kpi-app-overview.md`. Overview menjawab *apa dan dalam fase apa*; dokumen ini
menjawab *urutan kerja, bentuk data, dan cara menyatakan selesai*.

Sasaran: jalur harian hidup sebelum 1 Januari 2027. F2/F3 hanya dicantumkan sebagai lanjutan, tidak dirinci.

---

## 1. Prasyarat sebelum slice pertama

| Hal | Status | Catatan |
| --- | --- | --- |
| PostgreSQL lokal | **jalan** | Container OrbStack `kpi-postgres` (postgres:17-alpine, volume `kpi_pgdata`, port 5432). Migration awal sudah dijalankan |
| Node + cargo | ada | `npm run dev` menjalankan server, queue, vite sekaligus |
| Dokumen framework | ada | `node .agents/skills/writing-laravel-rust-apps/scripts/docs-path.mjs` → `laravel-rust-0.3.0/docs` |
| Kredensial TaskMgr | ada | Login per pengguna; tidak disimpan di repo |
| Daftar produk yang disinkronkan | perlu diputuskan Lead | Hanya produk yang dipegang tim app |
| Konfigurasi Documenso | ada di `~/www/task-mgr-mgr/.env` | Baru dipakai di F2 |

Perintah harian: `cargo run -- make:migration <name>`, `cargo run -- migrate`, `npm run dev`,
`cargo test`, `npm run types:check`.

## 2. Peta modul → berkas

Ikuti struktur skeleton; satu domain satu modul, tanpa lapisan abstraksi tambahan.

| Domain | Model (`src/models/`) | Handler (`src/http/handlers/`) | Lain |
| --- | --- | --- | --- |
| Identitas & karyawan | `employee.rs`, `login_fallback.rs` | `session.rs`, `employees.rs` | `src/actions/taskmgr/authenticate.rs` |
| TaskMgr (klien) | — | — | `src/actions/taskmgr/{client,tasks,worklogs}.rs` |
| Perencanaan | `plan_item.rs` | `plan.rs` | `src/actions/plan/carry_over.rs` |
| Produk terpilih | `product.rs` | `products.rs` | `src/jobs/sync_tasks.rs` |
| Worklog | `worklog_entry.rs` | `worklog.rs` | `src/jobs/push_worklog.rs` |
| Support cepat | `support_capture.rs` | `support.rs` | `src/jobs/publish_support.rs` |
| Catatan & bukti | `note.rs`, `evidence.rs` | `notes.rs`, `evidence.rs` | — |
| Penilaian | `assessment.rs` | `assessments.rs` | — |
| Periode & ekspor | `period.rs`, `export_run.rs` | `periods.rs`, `exports.rs` | `src/actions/export/{weekly_plan,period}.rs` |
| Audit | `audit_event.rs` | — | dipanggil dari action lain |

Klien TaskMgr adalah satu modul sendiri (`src/actions/taskmgr/`) karena ia satu-satunya jalur yang bergantung
pada perilaku pihak luar: REST API untuk task, form web untuk worklog. Kalau TaskMgr berubah, hanya folder ini
yang tersentuh.

## 3. Skema data

Semua nama Inggris, migration forward-only, satu tabel satu migration (`laravel migrate:fresh` boleh selama
belum deploy).

**employees** — `id`, `name`, `level` (junior/senior/lead), `taskmgr_username` (unik), `joined_at`, `left_at`
(nullable), `timestamps`.

**login_fallbacks** — `id`, `taskmgr_username` (unik), `password_hash`, `last_verified_at`. Diperbarui setiap
login TaskMgr berhasil, dipakai hanya saat TaskMgr tidak merespons. Tanpa masa berlaku.

**products** — `id`, `code` (unik), `name`, `is_synced` (bool), `synced_at` (nullable). Baris dibuat dari master
produk TaskMgr; `is_synced` diatur Lead lewat halaman Produk dan boleh diubah kapan saja.

**tasks_cache** — `id`, `taskmgr_task_id` (unik), `product_code`, `module_code`, `title`, `type_code`,
`severity_code`, `status`, `pre_assigned_user_id`, `taken_by_user_id`, `dev_done_at`, `qc_done_at`,
`synced_at`.

**plan_items** — `id`, `week` (tanggal Senin, date), `employee_id`, `product_code`, `taskmgr_task_id`
(nullable), `title`, `exec_date` (nullable), `priority` (high/medium/low), `is_adhoc`, `carry_over`,
`first_planned` (date), `blocker`, `status` (not_started/in_progress/blocked/done/declined),
`done_date` (nullable), `origin` (planned/adhoc/support/unplanned_done), `created_by_employee_id`,
`backfilled_at` (nullable), `backfilled_by_employee_id` (nullable), `timestamps`. Unique: (`week`, `employee_id`,
`taskmgr_task_id`) bila ada task; untuk POA tanpa tiket dipakai `id`.

**worklog_entries** — `id`, `employee_id`, `taskmgr_task_id`, `work_date`, `hours` (numeric 4,2),
`description`, `idempotency_key` (unik), `status` (queued/sending/sent/needs_check/already_exists/cancelled),
`attempts`, `last_error`, `sent_at`, `resolved_by_employee_id` (nullable), `resolved_at`, `timestamps`.

**support_captures** — `id`, `employee_id`, `product_code`, `module_code`, `problem`, `source`
(chat_group/pm/qa/client), `hours`, `work_date`, `reported_by`, `existing_task_id` (nullable),
`created_task_id` (nullable), `plan_item_id` (nullable), `status` (draft/queued/published/failed), `timestamps`.

**notes** — `id`, `employee_id`, `kind` (training/documentation/sharing/code_review/process_improvement),
`title`, `detail`, `occurred_at`, `status` (draft/submitted/verified/rejected), `reviewed_by_employee_id`,
`reviewed_at`, `reject_reason`, `backfilled_at`, `backfilled_by_employee_id`, `timestamps`.

**evidences** — `id`, `note_id`, `kind` (file/link), `path_or_url`, `label`, `uploaded_by_employee_id`,
`timestamps`. Berkas disimpan lewat storage lokal (`store_as`, nama ditentukan sistem, bukan nama kiriman user).

**assessments** — `id`, `employee_id`, `period` (YYYY-MM), `dimension` (team_communication/stakeholder),
`positive_feedback`, `total_feedback`, `note`, `source`, `timestamps`. Unique: (`employee_id`, `period`,
`dimension`).

**periods** — `id`, `period` (YYYY-MM, unik), `locked_at`, `locked_by_employee_id`.

**export_runs** — `id`, `kind` (weekly_plan/period), `period`, `format` (tsv/xlsx/csv/json), `path`,
`created_by_employee_id`, `created_at`.

**audit_events** — `id`, `actor_employee_id`, `action`, `target_type`, `target_id`, `before` (jsonb),
`after` (jsonb), `created_at`.

**sync_runs** — `id`, `kind` (tasks), `started_at`, `finished_at`, `status`, `records_seen`, `records_changed`,
`error`.

## 4. Aturan yang tidak boleh dilanggar implementasi

1. **Worklog dikirim ke TaskMgr lewat form web** (`POST /tasks/:id/worklogs`, cookie sesi pengguna +
   `X-CSRF-Token`), bukan API. Tidak ada ID balikan, jadi tidak ada asumsi ID.
2. **Idempotency key** worklog = hash(employee, task, tanggal, jam, deskripsi ternormalisasi). Satu baris
   `worklog_entries` = satu pengiriman.
3. **Kebijakan retry**: hanya untuk kegagalan sebelum data terkirim (koneksi gagal, TaskMgr down, 4xx yang jelas
   menolak). Timeout/5xx setelah data mungkin terkirim → `needs_check`, tidak diulang otomatis.
4. **Antrean tidak kedaluwarsa.** `queued` bertahan sampai punya status akhir (`sent`, `already_exists`,
   `cancelled`). Setelah login TaskMgr berhasil, antrean pengguna itu langsung dikirim berurutan (job
   `push_worklog`) tanpa input ulang, memakai `work_date` aslinya.
5. **Sesi TaskMgr adalah prasyarat kirim.** Sesi kedaluwarsa → antrean tetap `queued`, UI menonaktifkan tombol
   kirim dan meminta login.
6. **Ekspor weekly plan**: TSV, nama `weekly-plan_<Senin>.tsv`, kolom `Project, Task, Execution Date, Priority,
   Is AdHoc, Carry Over, First Planned, Blocker / Issue, Status, Done Date` lalu `PIC`. `Task` = judul tanpa ID;
   baris "selesai tapi tak terencana" memakai `Not planned` + `Done`; `Done Date` hanya bila di dalam rentang
   minggu; `Is AdHoc`/`Carry Over` = `Y`/`N`; tab/newline dibersihkan.
7. **Minggu selalu dinormalisasi ke Senin** di satu tempat (helper tunggal), tidak diulang di tiap handler.
8. **Periode terkunci menolak tulisan**; koreksi hanya lewat revisi bernomor yang tercatat di `audit_events`.
9. **Tidak ada skor** yang dihitung atau disimpan. Ekspor memuat fakta.
10. **Backfill** selalu mengisi `backfilled_at` + `backfilled_by_employee_id`, tidak pernah menimpa jejak asli.

## 5. Urutan slice Day-1

Status 10 Des 2026: **S0 dan S1 selesai** (login TaskMgr + fallback + tabel karyawan, 6 tes hijau). Slice
berikutnya: S2.

Setiap slice harus lulus kriteria penerimaan sebelum slice berikutnya dimulai. Estimasi orang-hari.

**S0 — Fondasi (2)** · PostgreSQL jalan, migration awal hijau, layout + navigasi Inertia, halaman kosong per
menu, konfigurasi TaskMgr (base URL) terbaca dari env.
*Selesai bila:* `cargo run -- migrate` bersih, `npm run dev` membuka Beranda, `cargo test` hijau.

**S1 — Identitas: login TaskMgr + fallback + karyawan (3)** · Login memakai akun TaskMgr; setiap login sukses
memperbarui `login_fallbacks`; bila TaskMgr tidak merespons dan hash cocok, masuk mode terbatas (banner);
halaman Karyawan CRUD (lead).
*Selesai bila:* tes membuktikan login normal, login saat TaskMgr mati (mock), dan karyawan bisa dibuat/diubah.

**S2 — Halaman Produk + sinkronisasi task (4)** · Halaman Produk menampilkan semua produk dari master TaskMgr
dengan centang "sinkronkan"; Lead bisa menambah/mengurangi pilihan kapan saja tanpa deploy. Saat pilihan
berubah, job `sync_tasks` menarik task produk yang baru dicentang dan berhenti menarik yang dilepas (data lama
tetap tersimpan, hanya tidak diperbarui). `sync_runs` mencatat hasil; banner menampilkan sinkron terakhir.
*Selesai bila:* mencentang produk baru memunculkan task-nya di aplikasi, melepas centang menghentikan
pembaruan tanpa menghapus data lama, produk lain tidak pernah ikut tertarik.

**S3 — Plan POA inline + ekspor weekly plan (4)** · Tabel editable (PIC, produk, judul, tanggal, prioritas,
status, blocker), POA tanpa tiket, carry-over satu klik dengan `first_planned`, item selesai tak terencana
otomatis muncul, tombol ekspor menghasilkan TSV sesuai aturan §4.6.
*Selesai bila:* isi plan satu minggu, ekspor, dan berkasnya cocok kolom demi kolom dengan format lama.

**S4 — Worklog + antrean keluar (5)** · Form worklog, penyimpanan lokal, pengiriman lewat form web TaskMgr, tiga
status akhir, halaman status kirim, flush otomatis setelah login berhasil.
*Selesai bila:* skenario mati-nyala lulus — TaskMgr dimatikan, 3 entri dibuat, layanan hidup, login, ketiganya
terkirim tanpa isi ulang; satu entri `needs_check` bisa diselesaikan "sudah ada"/"kirim ulang".

**S5 — Support cepat (3)** · Satu formulir → buat task (API) → worklog (S4) → `plan_item` bertanda adhoc.
Atribut task di-hardcode sesuai kemampuan API; bila `existing_task_id` diisi, pembuatan task dilewati.
*Selesai bila:* satu aksi menghasilkan task, worklog, dan item plan yang saling tertaut; pembuatan task gagal
tidak menghilangkan catatan.

**S6 — Catatan + bukti + verifikasi (3)** · CRUD catatan per jenis, unggah berkas/link, alur
draft→submitted→verified/rejected dengan alasan; hanya verified masuk ringkasan.
*Selesai bila:* anggota mengajukan, lead menolak dengan alasan, anggota memperbaiki, lead memverifikasi; semua
perubahan tercatat di `audit_events`.

**S7 — Penilaian atasan (1)** · Form bulanan dua dimensi, satu baris per orang per periode.
*Selesai bila:* lead menyimpan penilaian dan nilainya muncul di ringkasan periode.

**S8 — Backfill (2)** · Lead mengisi plan, catatan, worklog, penilaian untuk tanggal lampau; semua entri
bertanda backfill dan terlihat bedanya.
*Selesai bila:* data minggu lalu bisa dilengkapi tanpa mengubah jejak entri asli.

**S9 — Ekspor periode + kunci (3)** · Ringkasan per orang per bulan, ekspor Excel/CSV/JSON dengan lembar
penjelasan, kunci periode menolak tulisan.
*Selesai bila:* ekspor bulan berjalan menghasilkan tiga format dari data yang sama, dan periode terkunci
menolak perubahan.

**S10 — Cutover (1)** · Seed karyawan, pilih produk, uji offline end-to-end, panduan satu halaman untuk tim.
*Selesai bila:* checklist §7 lulus di lingkungan yang akan dipakai tim.

Total ±31 orang-hari. Critical path: S1 → S2 → S4 (worklog adalah bagian paling berisiko karena bergantung pada
form web TaskMgr). S3, S6, S7 bisa berjalan paralel oleh orang berbeda setelah S0–S1 selesai.

## 6. Lanjutan (tidak dirinci di sini)

- **F2**: impor unduhan Odoo untuk rekonsiliasi, klasifikasi bug/support + durasi + SLA sebagai fakta, dashboard
  kelengkapan, notifikasi, cuti + Documenso (rebuild dari konsep di `task-viewer`).
- **F3**: PR/MR Git, notifikasi chat, tren antar periode, layar audit.

## 7. Definisi selesai Day-1

1. Tim login dari aplikasi baru setiap hari; tidak perlu TaskMgr untuk melihat task dan plan.
2. Plan mingguan dibuat dan diedit inline; ekspor TSV keluar dengan kolom yang sama seperti aplikasi lama.
3. Worklog masuk ke TaskMgr dari aplikasi; entri yang tertunda terkirim otomatis setelah login berhasil.
4. Support tanpa tiket tercatat sebagai task + worklog + item plan dalam satu aksi.
5. Catatan beserta bukti terverifikasi Lead; hanya yang terverifikasi ikut ekspor.
6. Penilaian atasan bulanan terisi; backfill bisa dipakai melengkapi yang tertinggal.
7. Ekspor periode menghasilkan Excel/CSV/JSON; periode bisa dikunci.
8. Skenario TaskMgr mati diuji nyata (bukan diasumsikan): plan/worklog tetap bisa diisi dan semuanya masuk
   setelah layanan pulih.

## 8. Pembagian kerja

| Peran | Fokus | Slice |
| --- | --- | --- |
| Backend 1 | Klien TaskMgr, identitas, worklog/antrean | S1, S2, S4, S5 |
| Backend 2 | Plan, catatan/bukti, penilaian, ekspor | S3, S6, S7, S9 |
| Frontend | Tabel plan inline, form cepat, halaman status kirim, dashboard ringkas | mendampingi S3–S7 |
| Lead | Keputusan produk terpilih, verifikasi harian, uji cutover | S0, S10 |

Kalau tim hanya dua orang: kerjakan berurutan S0→S1→S2→S3→S4→S5, lalu S6–S9; cuti dan F2 menunggu setelah live.

## 9. Risiko yang mengubah rencana

- **Form worklog TaskMgr berubah** (nama field, CSRF, alur) → S4 meleset. Mitigasi: isolasi di
  `src/actions/taskmgr/worklogs.rs` + tes yang gagal keras saat bentuk respons berubah.
- **API create task tidak menerima atribut support** yang diasumsikan → S5 menyusut jadi "catat + worklog"
  tanpa pembuatan task otomatis; item plan tetap dibuat.
- **PostgreSQL belum siap** → seluruh slice tertahan; ini prasyarat, bukan risiko.
- **Waktu 3 minggu** → kalau meleset, yang dipotong berurutan: S9 (ekspor periode, sementara manual),
  S8 (backfill manual), S7 (penilaian manual). S1–S5 tidak boleh dipotong karena itu jalur harian.
