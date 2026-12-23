# Arsitektur Integrasi — Aplikasi KPI Tim Developer

Status: keputusan arsitektur, mengikat implementasi. Pemilik: Rajif. Revisi 11 Des 2026.

Dokumen ini menjawab satu pertanyaan: **data ini milik sistem mana, dan lewat pintu apa ia bergerak.**
`kpi-app-overview.md` menjawab *apa dan dalam fase apa*; `kpi-app-execution-plan.md` menjawab *urutan,
skema, dan cara menyatakan selesai*. Bila ada pertentangan soal batas sistem, dokumen ini yang menang.

---

## 1. Posisi aplikasi

TaskMgr tetap sistem pencatat task: identitas task, produk/modul, status, worklog sebagai kewajiban
administrasi, dan akun pengguna. Aplikasi KPI **bukan pengganti dan bukan task manager kedua**. Ia satu
tempat kerja harian untuk tim app — permukaan baca yang nyaman di atas data TaskMgr, karena TaskMgr tidak
nyaman dipakai harian dan laporannya tidak bisa diandalkan — plus lapisan data KPI yang memang tidak ada
di TaskMgr: plan/POA, catatan beserta bukti, verifikasi, penilaian, periode, dan ekspor.

Konsekuensinya: tidak ada task yang hanya hidup di aplikasi KPI. Setiap pekerjaan yang wajib ada di TaskMgr
dibuat di TaskMgr **lewat aplikasi ini**, dan setiap entri kerja diketik sekali di sini lalu diteruskan.
Bukan diketik dua kali, bukan digabung manual di akhir periode, dan tidak ada nama produk/modul/orang yang
diketik ulang sebagai teks bebas.

| Sistem | Peran | Pemilik data |
| --- | --- | --- |
| TaskMgr | sistem pencatat task & akun | task, status task, produk/modul, worklog yang tersampaikan |
| Aplikasi KPI (ini) | tempat kerja harian + lapisan data KPI | plan/POA, catatan + bukti, verifikasi, penilaian, periode, ekspor; salinan baca task |
| Odoo | pembukuan jam, dibaca Lead akhir periode | angka jam laporan (mulai F2, lewat impor) |
| Documenso / DocuSeal | tanda tangan cuti (F2) | status envelope |
| Aplikasi baru (belum diketahui) | konsumen atau pemasok data | hanya lewat API §6, tidak pernah lewat database |

Non-tujuan yang eksplisit: bukan pengganti TaskMgr, bukan task manager kedua, bukan hub/ESB yang
mem-proxy semua sistem, dan bukan tempat menyimpan rumus atau skor KPI (lihat overview §5.2).

## 2. Batasan keras

Melanggar salah satu butir di bawah berarti arsitekturnya sudah bergeser dan harus dibahas, bukan ditambal.

1. **Tidak ada task yang hanya hidup di aplikasi KPI.** Task selalu lahir di TaskMgr dan punya ID TaskMgr.
   Aplikasi tidak pernah membuat nomor task sendiri, termasuk nomor sementara yang ditampilkan sebagai task.
2. **Layar tidak pernah memanggil sistem eksternal saat request.** Semua baca berasal dari salinan lokal
   (read model). Ini bukan mitigasi saat TaskMgr down, ini bentuk normalnya.
3. **Tulisan ke sistem lain dicoba langsung saat request.** Bila sistem tujuan tidak bisa dihubungi,
   baris `integration_outbox` tetap `pending` dan job mengantre ulang. Kegagalan kirim tidak pernah
   menjadi kegagalan input pengguna.
4. **Aplikasi lain tidak boleh terhubung ke PostgreSQL aplikasi ini.** Integrasi hanya lewat API dan webhook.
5. **Nama tidak pernah disimpan sebagai teks bebas** untuk hal yang punya master: produk, modul, karyawan,
   tipe, status. Yang disimpan adalah kode/ID; teks diresolusi saat render dan saat ekspor.
6. **DTO pihak ketiga berhenti di `src/integration/`.** Bentuk TaskMgr (mis. `TaskMgrTask`) tidak boleh
   muncul di handler, halaman, atau API publik.
7. **Salinan hanya satu arah.** TaskMgr → salinan lokal. Data KPI tidak pernah ditimpa hasil baca dari
   TaskMgr, karena TaskMgr tidak membedakan mana yang berasal dari aplikasi ini.
8. **Satu field satu penulis.** Bila suatu saat ada dua sistem yang wajar menulis field yang sama, konflik
   masuk antrean tinjau manusia (pola "perlu dicek" overview §5.5), bukan diselesaikan last-write-wins.

## 3. Kepemilikan per field

Tabel ini yang dipakai saat menentukan "boleh tidak aplikasi ini menulis field itu".

| Entitas.field | Pemilik | Arah terhadap aplikasi | Bila berbeda |
| --- | --- | --- | --- |
| `tasks_cache.*` (judul, status, tipe, severity, PIC, tanggal selesai) | TaskMgr | masuk (salinan) | TaskMgr menang |
| `products.*` (kode, nama, kategori) | TaskMgr | masuk (salinan) | TaskMgr menang |
| `products.is_synced` | Aplikasi | lokal | — |
| `users.name`, `users.taskmgr_username`, `users.taskmgr_user_id` | TaskMgr | masuk saat login | TaskMgr menang |
| `users.level`, `joined_at`, `left_at` | Aplikasi | lokal | hanya ada di sini |
| `employee_accounts.*` | sistem asal | masuk | sistem asal menang |
| `plan_items.*` | Aplikasi | keluar (opsional) | aplikasi menang |
| `plan_items` → task (referensi) | TaskMgr | rujukan | — |
| `worklog_entries.*` (tanggal, jam, deskripsi) | Aplikasi | keluar | aplikasi menang |
| `worklog_entries.status` (queued/sent/needs_check/…) | Aplikasi | lokal | — |
| `support_captures.*` | Aplikasi | keluar (membuat task) | aplikasi menang |
| `notes.*`, `evidences.*`, `assessments.*` | Aplikasi | lokal | tidak diekspos untuk ditulis |
| `periods.locked_at`, `periods.locked_by` | Aplikasi | final | — |
| `export_runs.*` | Aplikasi | lokal | — |
| Angka jam laporan periode | Odoo (mulai F2) | masuk lewat impor berkas | selisih ditinjau Lead, tidak ditimpa |

Aturan bacanya: semua pemilik di atas boleh **dibaca** oleh siapa pun yang punya izin; yang dibatasi adalah
penulisan.

## 4. Bentuk data

Tambahan skema yang membuat integrasi tidak menuntut migrasi tiap kali sistem baru muncul. Semuanya
forward-only, satu tabel satu migration.

**`external_refs`** — satu-satunya jalan menghubungkan entitas KPI ke objek di sistem lain.

    id, entity_type (plan_item | worklog_entry | task_cache | support_capture | note),
    entity_id, system (taskmgr | odoo | <sistem baru>), external_id, external_url,
    synced_at, meta (jsonb), timestamps
    unique (system, entity_type, entity_id); index (system, external_id)

Helper tunggal `link(entity, system, external_id)` dan `ref_of(entity, system)`; tidak ada handler yang
menulis `external_refs` sendiri.

**`employee_accounts`** — karyawan sebagai identitas kanonik, akun per sistem sebagai pemetaan.

    id, employee_id, system, external_id, username, meta (jsonb), timestamps
    unique (system, external_id)

**`api_clients`** — konsumen mesin dari API §6. Token disimpan sebagai hash, dicabut dengan `active = false`.

    id, name, token_hash, scopes (jsonb), active, last_used_at, timestamps

**`integration_outbox`** — generalisasi antrean keluar. Satu baris per kejadian yang harus sampai ke sistem lain.

    id, system, event_type (plan.changed | note.verified | worklog.sent | task.created),
    entity_type, entity_id, payload (jsonb), status (pending | sending | sent | failed | needs_check),
    attempts, last_error, next_attempt_at, sent_at, timestamps

Ditulis dalam transaksi yang sama dengan perubahan domain, dikirim job dispatcher. Aturan retry mengikuti
overview §5.5: hanya kegagalan sebelum data terkirim yang diulang.

**Perubahan pada tabel yang sudah ada (S2):**

- `tasks_cache.taskmgr_task_id` → `system` + `external_id`, `unique (system, external_id)`.
- `tasks_cache` diberi `synced_at` per baris dan `sync_runs` tetap jadi watermark per produk, supaya layar
  bisa menyatakan "data per kapan" tanpa menebak.
- `plan_items`, `worklog_entries`, `support_captures` tidak lagi menyimpan `taskmgr_task_id`; rujukan task
  lewat `external_refs`.

## 5. Pola yang mengikat implementasi

**5.1 Mirror (read model).** `products`, `tasks_cache`, dan data TaskMgr lain adalah salinan yang punya
watermark. Hanya job sinkronisasi yang menulis. Tidak ada layar yang menampilkan "memuat dari TaskMgr".

**5.2 Niat vs task.** Saat TaskMgr tidak merespons, yang disimpan lokal adalah niat (`support_captures`
berstatus `queued`, `correlation_id` buatan aplikasi), bukan task. Setelah pulih: buat task, terima ID,
tulis `external_refs`, tautkan plan item. UI menandai item itu "menunggu TaskMgr" dan tidak pernah
menampilkannya sebagai task resmi sebelum ID-nya ada. Bila pembuatan task gagal permanen, catatan tetap
tersimpan dan Lead menyelesaikannya (isi nomor tiket yang ada / buat manual).

**5.3 Penamaan.** Kolom yang bisa dipilih orang menyimpan kode. Nama berasal dari mirror saat render dan saat
ekspor, disertai kode sistem asalnya di kolom indeks. Referensi yatim (kode tidak ada di mirror) dilaporkan
sebagai tanda perubahan bentuk data di TaskMgr, bukan diperbaiki dengan mengetik ulang.

**5.4 Worklog.** Entri di aplikasi adalah catatan asli; salinan di TaskMgr adalah proyeksi. Tidak pernah
dibaca balik untuk menimpa versi lokal. Odoo tetap penerima tidak langsung dan hanya dibaca Lead.

**5.5 Idempotensi.** Setiap tulisan yang masuk dari luar atau keluar ke sistem lain membawa kunci idempoten
(hash ternormalisasi), dan pola anti-dobel overview §5.5 berlaku umum: satu isian satu baris, kirim ulang
hanya untuk kegagalan yang jelas.

**5.6 Konflik & rekonsiliasi.** Selisih antara aplikasi dan sistem lain tidak pernah ditimpa otomatis. Selisih
masuk antrean tinjau dengan dua jalan keluar yang jelas (dipakai / dilewati), seperti entri `needs_check`.

## 6. Pintu untuk aplikasi lain

Hanya API dan webhook. Aplikasi KPI adalah pemilik data KPI; aplikasi lain tidak memelihara task di sini.

**Bentuk respons** (sama untuk semua endpoint):

    { "data": ..., "meta": { "cursor": "...", "has_more": false } }
    { "error": { "code": "invalid_input", "message": "..." } }

Kode error stabil (`invalid_input`, `not_found`, `unauthorized`, `locked_period`, `duplicate_worklog`),
bukan teks bebas.

**Aturan kontrak:**

- Versi di path (`/api/v1`). Perubahan breaking → `/api/v2`; `v1` hidup minimal sampai satu periode tutup buku.
- Autentikasi per konsumen lewat `api_clients` (token + scope), bukan satu token global di env.
- Semua endpoint baca mendukung `updated_since` + cursor, supaya konsumen bisa polling inkremental.
- Semua endpoint tulis mewajibkan `Idempotency-Key`.
- Audit mencatat principal mesin (nama klien + scope), bukan nama tampilan.
- OpenAPI (`docs/api/openapi.yaml`, dibuat di P2 — belum ada) dan tes kontrak (`tests/api_contract.rs`) menjaga
  bentuk respons.

**Kandidat endpoint** (dibuka saat ada konsumen nyata, bukan sebelumnya):

    GET  /api/v1/employees
    GET  /api/v1/tasks?product=&status=&updated_since=
    GET  /api/v1/worklogs?employee=&from=&to=
    GET  /api/v1/plans?week=&employee=
    GET  /api/v1/notes?employee=&period=&status=verified
    GET  /api/v1/exports/{id}
    POST /api/v1/worklogs        (idempoten)
    POST /api/v1/notes           (opsional, fase lanjut)

**Webhook keluar** lewat `integration_outbox` + `webhook_subscriptions` (`consumer`, `url`, `secret`,
`events[]`, `active`). Aplikasi baru = satu baris langganan, tanpa mengubah flow.

## 7. Yang tidak dibangun

- Pencatatan task lokal atau nomor task sementara yang tampil sebagai task.
- Proxy langsung ke TaskMgr/Odoo dari handler atau halaman.
- Akses database aplikasi oleh aplikasi lain, atau sebaliknya.
- Master rumus/bobot/skor KPI, termasuk endpoint yang menghitung skor.
- Kolom `taskmgr_task_id`, `<sistem>_task_id` baru di tabel domain; gunakan `external_refs`.
- Lapisan abstraksi multi-provider (registry, `dyn`, konfigurasi provider) sebelum ada sistem kedua nyata.

## 8. Urutan penerapan

**P0 — sekarang, bersamaan dengan S2 (biaya nyaris nol):**

1. `tasks_cache`: `system` + `external_id`, `unique (system, external_id)`.
2. Tabel `external_refs` + helper `link`/`ref_of` (belum dipakai pemanggil sampai domainnya ada).
3. `src/actions/taskmgr/` → `src/integration/taskmgr/`; trait `TaskCatalog` dan `TaskWriter` dengan satu
   implementasi, semata-mata supaya tidak ada handler yang memanggil TaskMgr langsung.
4. `products.sync`/`sync_runs` tetap jadi watermark; layar menampilkan "sinkron terakhir".

**P1 — setelah jalur harian hidup (S4–S6 selesai):**

5. `api_clients` + middleware token + endpoint baca §6.
6. `integration_outbox` digeneralisasi dari job `push_worklog`, plus satu konsumen webhook nyata sebagai bukti.

**P2 — setelah F2:**

7. OpenAPI + tes kontrak + kebijakan deprecation.
8. Adapter kedua (impor Odoo atau aplikasi baru) memakai `external_refs`. Kalau adapter kedua tidak menuntut
   perubahan pada core, seam-nya terbukti.

## 9. Keputusan

Sudah diambil:

| # | Keputusan |
| --- | --- |
| 1 | TaskMgr tetap sistem pencatat task; aplikasi ini workspace + lapisan KPI, bukan task manager kedua |
| 2 | Status task milik TaskMgr; aplikasi hanya punya status plan dan status catatan, ditampilkan sebagai hal berbeda |
| 3 | Tidak ada task lokal maupun nomor task lokal; saat TaskMgr mati yang disimpan adalah niat |
| 4 | Nama/kode master tidak diketik ulang; disimpan sebagai kode, diresolusi dari mirror |
| 5 | Rujukan ke sistem lain lewat `external_refs`, bukan kolom per sistem |
| 6 | Integrasi keluar lewat `integration_outbox` + webhook; integrasi masuk lewat API berversi dengan klien terdaftar |
| 7 | Aplikasi lain tidak pernah mengakses database aplikasi ini |

Terbuka:

1. Apakah konsumen pertama butuh endpoint tulis selain worklog. Boleh menunggu sampai konsumennya ada.
2. Skema impor Odoo (bentuk berkas) — memengaruhi bentuk `external_refs` untuk Odoo, bukan arsitekturnya.
