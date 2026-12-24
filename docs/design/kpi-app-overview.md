# Aplikasi KPI Tim Developer — Overview Plan & Fitur

Status: mengikat sebagai overview; implementasi sudah berjalan (lihat `docs/progress.md` — S0/S1 selesai, S2
dikerjakan). Pemilik: Rajif. Revisi 11 Des 2026.
Isi: apa yang dibangun, untuk siapa, dan fase rilisnya. Skema data, endpoint, urutan slice, dan estimasi
masuk dokumen rencana eksekusi; batas sistem dan kepemilikan data masuk `integration-architecture.md`.

---

## 1. Latar belakang

KPI 2026 disusun manual: plan tanpa PIC, teks plan tidak bisa dicocokkan ke timesheet, bukti indikator
(dokumentasi, training, sharing, code review) tidak tercatat, dan rumus berubah tiap kuartal sampai ada sel
yang rusak. Aplikasi ini menggantikannya: **tiap orang mencatat pekerjaan beserta bukti saat kejadian, Lead
memverifikasi, data periode keluar rapi dan siap dihitung dengan aturan KPI yang berlaku.**

Rumus dan bobot KPI tidak ditanam di aplikasi karena berganti tiap tahun; aplikasi menjamin datanya lengkap,
konsisten, dan bisa diekspor (§5.2).

Target: jalur harian (plan, worklog, catatan, support) dipakai tim sebelum Januari 2027, laporan bulanan bisa
diekspor dari aplikasi, sisanya menyusul dan boleh dilengkapi Lead.

## 2. Keputusan arah

Aplikasi lama (`task-viewer`: Bun + Express + SQLite, satu `App.vue` ~3.000 baris) berjalan tetapi tambal
sulam. Arah: **bangun ulang dari nol sebagai satu aplikasi terpadu.**

- **Bukan migrasi data** — task disinkronkan ulang tahun depan; POA, catatan, dan penilaian mulai dari nol.
- **Rilis bertahap** — hanya jalur harian yang wajib hidup dulu; fitur lain menyusul dan boleh di-backfill
  Lead (§5.10).
- **Tahan saat TaskMgr down** — login punya jalur cadangan, data dibaca/ditulis lokal lebih dulu (§5.12).

## 3. Stack, integrasi & arsitektur

| Bagian | Pilihan | Catatan |
| --- | --- | --- |
| Backend | Laravel for Rust (`laravel-rust` 0.3, Axum) | Satu aplikasi, bukan kumpulan service |
| Database | PostgreSQL | Skema forward-only via migration |
| Frontend | Inertia v3 + Vue 3 + TypeScript + Tailwind v4 | Halaman server-rendered props (single-file components) |
| Antrean & jadwal | Queue database/Redis + scheduler | Pengiriman worklog, sinkronisasi task, ringkasan, notifikasi. Queue sudah aktif (`QUEUE_CONNECTION=database`); scheduler belum didaftarkan di `src/app.rs` |
| Berkas bukti | Storage lokal aplikasi | Sertifikat, materi, lampiran |
| TaskMgr — task & master data | REST API `/api/v1` (JWT) | Produk, modul, client, task, ubah status; create task membalas ID |
| TaskMgr — worklog | Form web `/tasks/:id/worklogs` (cookie sesi + CSRF) | Tidak ada API resmi; balasan HTML tanpa ID |
| Odoo | **Tanpa integrasi API** | Hanya dibaca Lead dari unduhan Odoo di akhir periode |
| Tanda tangan | Documenso (alternatif DocuSeal) | Kirim PDF + envelope, status lewat webhook |

Prinsip:

1. **TaskMgr sumber kebenaran** untuk akun, task, dan worklog; aplikasi menyimpan salinan lokal untuk laporan
   dan mode down.
2. **Satu domain satu modul** — planning, bukti, verifikasi, penilaian, worklog, ekspor tidak menumpang di file
   yang sama.
3. **Tulis lokal dulu, kirim belakangan** — kegagalan kirim tidak menghilangkan data pengguna.
4. **Konfirmasi kirim hanya sejauh yang bisa dibuktikan** — worklog tidak memberi ID balikan, jadi "terkirim"
   berarti diterima TaskMgr, bukan terverifikasi di sisi data (§5.5).
5. **Setiap angka bisa ditelusuri** ke barisnya: item plan mana, entri worklog mana, catatan mana, diverifikasi
   siapa.

### 3.1 Posisi & batas integrasi

Dirinci dan mengikat di [`integration-architecture.md`](integration-architecture.md). Ringkasnya:

- TaskMgr tetap **sistem pencatat task** (identitas task, status, akun). Aplikasi ini **workspace harian +
  lapisan data KPI**, bukan task manager kedua. Tidak ada task yang hanya hidup di sini.
- Layar membaca dari salinan lokal (read model), bukan memanggil TaskMgr saat render. Tulisan ke sistem lain
  dicoba langsung saat request; bila sistem tujuan tidak bisa dihubungi, baris outbox tetap `pending` dan job
  mencoba ulang. Aplikasi lain mengintegrasikan diri lewat API berversi + webhook, tidak pernah lewat database.
- Rujukan ke sistem lain disimpan di satu tabel `external_refs`; kolom `<sistem>_task_id` tidak ditambah lagi.
- Nama produk/modul/karyawan disimpan sebagai kode, diresolusi dari salinan; yang boleh berupa teks bebas
  hanya isian naratif (judul plan, deskripsi worklog, masalah support, catatan penilaian).

## 4. Pengguna dan hak akses

| Peran | Siapa | Bisa melakukan |
| --- | --- | --- |
| Anggota | Junior / Senior Developer | Plan mingguan sendiri, worklog, catatan training/dokumentasi/sharing/code review + bukti, catat support, lihat ringkasan sendiri, cari task dari produk yang disinkronkan |
| Lead | Ditunjuk lewat `users:role`, bukan hardcode | Semua di atas + verifikasi/tolak bukti, penilaian atasan, ubah PIC & status plan, backfill, kunci periode, ekspor, halaman Produk, halaman Karyawan |

Tidak ada role Viewer: laporan untuk atasan/HR selalu lewat ekspor akun Lead. Level (Junior/Senior/Lead)
disimpan di aplikasi karena TaskMgr tidak menyimpannya.

Aturan pelaksanaan role (sudah berjalan, berbasis `spatie-laravel-permission`):

- Anggota adalah peran default saat login pertama; daftar peran ada di `src/actions/roles.rs`.
- Perubahan peran dan data karyawan hanya boleh dilakukan Lead; backend menolak, bukan hanya menyembunyikan
  tombol. Data orang lain menghasilkan 404, halaman khusus Lead menghasilkan 403.
- Peran dibaca dari DB setiap request. Lead pertama ditetapkan dengan `laravel users:role <username> lead`.
- Lead terakhir tidak bisa menurunkan dirinya sendiri. Setiap perubahan peran dicatat ke log aplikasi.

## 5. Fitur

### 5.1 Master karyawan & taksonomi kegiatan — F1
- Karyawan: nama, level, tanggal masuk/keluar tim, akun TaskMgr.
- Daftar resmi produk/sistem dan client, supaya tidak ada ejaan ganda.
- Taksonomi untuk semua form: jenis catatan (training, dokumentasi, sharing knowledge, code review, process
  improvement), status POA, jenis tiket (bug, support, task). Ini data, bukan rumus.
- **Produk yang disinkronkan dipilih Lead lewat halaman Produk.** TaskMgr memuat semua produk organisasi;
  hanya produk dicentang yang task-nya ditarik, dan pilihannya bisa diubah kapan saja.

### 5.2 Parameter KPI: sengaja tidak dibangun
Tidak ada master indikator/target/bobot/rumus. KPI berganti tiap tahun — bahkan antar kuartal — jadi
menyimpannya sebagai master justru mengunci aplikasi pada satu versi rumus.

Penggantinya: **data mentah lengkap dan konsisten**, diekspor di akhir bulan/kuartal/tahun lalu diformat sesuai
aturan yang berlaku (Lead, dibantu AI). Empat penjaga:

1. **Taksonomi tetap** — kategori dan status tidak berubah-ubah, angka antar periode tetap bisa dibandingkan.
2. **Data mentah, bukan angka jadi** — item plan dan statusnya, jam worklog, jumlah catatan terverifikasi per
   jenis, tiket selesai beserta durasinya.
3. **Kelengkapan diukur** — dashboard menampilkan yang masih kosong per orang per bulan.
4. **Ekspor fitur utama** — satu berkas per periode: data mentah, indeks bukti, penjelasan kolom; cukup diolah
   siapa pun (termasuk AI) menjadi format laporan apa pun.

Aplikasi tidak menampilkan skor KPI dan tidak menyimpan angka hasil penilaian.

### 5.3 Weekly Plan (POA) — F1
- Dibuat langsung di halaman plan: PIC, produk, judul, minggu; nomor tiket opsional.
- Lead bisa membuatkan POA untuk anggota.
- Status: Not Started, In Progress, Blocked, Done, Declined. Ditunda ke minggu berikutnya adalah penanda
  carry-over, bukan status terpisah.
- Carry-over satu klik dengan riwayat minggu asal; semua sel diedit inline di tabel.

### 5.4 Catatan mandiri dengan bukti — F1
- Training/self development, dokumentasi modul, sharing knowledge, code review, process improvement.
- Wajib bukti: unggah berkas atau tempel link, dengan pratinjau.
- Status: Draf → Diajukan → Diverifikasi / Ditolak (dengan alasan). Hanya yang terverifikasi masuk ringkasan
  dan ekspor.
- Pencatat diambil dari sesi login; pengisian atas nama orang lain hanya oleh Lead dan ditandai backfill
  (§5.10).
- Tautan otomatis ke PR/MR Git: fase lanjut.

### 5.5 Worklog: isi di aplikasi, kirim ke TaskMgr — F1, rekonsiliasi Odoo F2
- Anggota mengisi: tanggal, jam, task/proyek, deskripsi.
- Entri disimpan lokal dulu, lalu dikirim ke **TaskMgr** lewat form web `/tasks/:id/worklogs` memakai cookie
  sesi TaskMgr pengguna + token CSRF. **Tidak ada penulisan ke Odoo**; Odoo hanya dibaca Lead di akhir periode.
- Kalau TaskMgr down, entri masuk antrean keluar dan dikirim saat layanan kembali.
- Entri di aplikasi adalah **catatan asli**; salinan di TaskMgr adalah proyeksi. Tidak pernah dibaca balik
  untuk menimpa versi lokal (lihat `integration-architecture.md` §5.4).

Batasan yang mengikuti:

- **Tidak ada ID balikan** — balasan TaskMgr berupa HTML, bukan objek dengan ID.
- **Butuh sesi pengguna yang masih hidup** — pengiriman tertunda hanya jalan selama sesi TaskMgr orang itu
  valid; kalau kedaluwarsa, pengguna diminta login ulang sebelum antrean dikirim.
- **Anti dobel di sisi aplikasi**, bukan dengan menanyakan ke TaskMgr: satu isian = satu baris antrean, tombol
  terkunci selama proses, dan pengiriman ulang hanya untuk kegagalan yang jelas (ditolak / tidak terhubung).
  Kegagalan ambigu (timeout setelah data mungkin terkirim) tidak diulang otomatis; entri ditandai **"perlu
  dicek"** dengan tautan ke task supaya pengguna memeriksa sendiri.
- **Pembacaan worklog belum tersedia lewat API.** Kalau nanti terbukti bisa dibaca, pengecekan sebelum kirim
  dipakai sebagai pengaman tambahan; kalau tidak, pengaman di atas yang berlaku.

**Penjaminan penyelesaian di akhir** — ini syarat yang dipegang, bukan harapan:

- **Antrean tidak pernah kedaluwarsa.** Entri tertunda tersimpan sampai berhasil terkirim; tidak ada batas
  waktu yang membuang entri.
- **Setelah login ulang berhasil, antrean jalan sendiri.** Semua entri tertunda dikirim berurutan tanpa input
  ulang, memakai tanggal asli kejadian — jadi periode yang tertinggal ikut terisi walau dikirim belakangan.
- **Entri "perlu dicek" punya jalan keluar.** Pengguna melihat tautan task-nya, lalu memilih "sudah ada"
  (ditutup tanpa kirim) atau "kirim ulang".
- **Setiap entri berakhir pada status akhir** — terkirim, sudah ada, atau dibatalkan pengguna. Tidak ada entri
  yang menggantung tanpa keputusan.
- **Bisa diuji:** matikan TaskMgr, isi beberapa entri, nyalakan layanan, login, lalu pastikan semua entri
  masuk tanpa isi ulang.

Rekonsiliasi dengan Odoo (F2, berbasis berkas):

- Akhir periode Lead mengunduh data Odoo seperti biasa.
- Aplikasi bisa **mengimpor berkas itu** lalu membandingkan jam per orang per tanggal: entri aplikasi yang
  tidak ada di Odoo, entri Odoo tanpa catatan aplikasi (dev mengisi langsung ke Odoo), dan jam yang berbeda.
  Selisih tidak ditimpa; masuk antrean tinjau Lead.
- **Total jam laporan memakai angka Odoo.** Sebelum impor tersedia (Day-1), ekspor aplikasi memuat jam per
  entri dan per task; pencocokan ke Odoo dilakukan manual oleh Lead.

### 5.6 Support cepat: catatan → task → worklog — F1

Penilaian **Support** jarang punya tiket: biasanya ada issue di grup dan developer langsung membantu. Satu
formulir pendek, tiga hasil:

1. Developer menulis catatan: produk/modul, masalah, tanggal, jam, sumber (grup chat, PM, QA, client), opsional
   nomor tiket lama.
2. Aplikasi **membuat task** lewat API TaskMgr (create task membalas ID, jadi ID-nya disimpan) memakai atribut
   yang sudah ada di API: `isSupport`, `isAdHoc`, `adHocRaisedBy` (sumber), `adHocReason` (masalah),
   `preAssignedUserID` (developer), `reportedAt`, plus produk/modul/tipe/prioritas.
3. Aplikasi **membuat worklog** pada task tersebut dengan jam dari catatan, lewat mekanisme §5.5.
4. Task **otomatis masuk POA minggu berjalan** bertanda pekerjaan tak terencana — support tidak luput dari plan
   dan tidak dihitung sebagai kegagalan planning.
5. Catatan tersimpan sebagai bukti: pelapor, waktu, tautan task.

Nilai tipe/severity/prioritas/status awal **di-hardcode dulu**, disesuaikan saat development melihat perilaku
API TaskMgr. Kalau TaskMgr down, catatan tertunda dan dikirim saat layanan kembali; kalau issue sudah punya
tiket, isi nomor tiket dan pembuatan task dilewati.

**Saat TaskMgr tidak merespons**, yang disimpan lokal adalah *niat* (`support_captures` berstatus `queued`
dengan `correlation_id`), bukan task. Job membuat task begitu layanan hidup, lalu menulis `external_refs` dan
menautkan item plan. UI menandai "menunggu TaskMgr"; item tidak pernah tampil sebagai task resmi sebelum ID
TaskMgr ada. Aplikasi tidak pernah membuat nomor task sendiri
(`integration-architecture.md` §2 butir 1, §5.2).

### 5.7 Bug & support: klasifikasi dan durasi — F2
- Klasifikasi bug/support/task dari jenis tiket dan kata kunci.
- Satu tiket satu item: tanggal mulai, tanggal selesai, durasi hari kerja, total jam.
- SLA per level (mis. bug ≤ 3 hari kerja, support ≤ 2 hari kerja) ditampilkan sebagai **fakta** selesai
  dalam/melewati batas, bukan nilai.
- Catatan support cepat (§5.6) jadi sumber utama item support, tidak bergantung tiket resmi.

### 5.8 Penilaian atasan — F1
- Form bulanan: Team Communication / Collaboration (anggota), Stakeholder Communication (Lead).
- Isian: jumlah feedback positif, total feedback, catatan singkat, sumber (PM, QA, client, atasan).

### 5.9 Cuti & tanda tangan digital — F2 (development ulang)
- Pengajuan cuti, ringkasan tanggal, pengganti, tanda tangan lewat Documenso.
- Dibangun ulang dari konsep, bukan disalin. Bahan yang sudah ada di `task-viewer` dan dipakai lagi:
  - PDF form cuti dibuat sendiri oleh aplikasi, lalu dikirim sebagai envelope.
  - Alur Documenso: `envelope/create` (payload + PDF, dua penanda tangan berurutan) lalu `envelope/distribute`;
    posisi bidang tanda tangan masih koordinat tetap per halaman.
  - Status kembali lewat webhook (`DOCUMENSO_WEBHOOK_SECRET`), dengan `externalId` untuk mencocokkan pengajuan.
  - Konfigurasi: `DOCUMENSO_API_BASE`, `DOCUMENSO_API_TOKEN`, `SIGNING_PROVIDER` (`documenso`/`docuseal`).
    Nilainya diambil dari konfigurasi lama saat development, tidak ditulis di repo.
- Ditempatkan setelah jalur harian karena tidak menahan pencatatan KPI.
- Rencana realisasi (skema, slice L0–L6, keputusan terbuka): [`leave-plan.md`](leave-plan.md).

### 5.10 Backfill oleh Lead — F1
- Lead mengisi atau melengkapi data periode lampau: POA, catatan, worklog, penilaian.
- Entri backfill ditandai (Lead, waktu pengisian, tanggal kegiatan asli) supaya jelas mana yang dicatat saat
  kejadian.
- Tujuan: fitur yang menyusul tidak membuat data Januari–Maret bolong.

### 5.11 Pengumpulan data & ekspor periode — F1 bulanan, F2 periode panjang
- Ringkasan per orang: POA (selesai/ditunda/dibatalkan/carry-over), jam worklog dan kaitan POA, catatan
  terverifikasi per jenis, tiket bug/support selesai beserta durasi, penilaian atasan.
- Ekspor satu klik per periode (bulan/kuartal/tahun): Excel + CSV + JSON — data mentah, indeks bukti,
  penjelasan kolom.
- Format laporan (Numerator/Denumerator/Nilai, pembobotan) disusun di luar aplikasi; hasilnya tidak diimpor
  balik.
- Kunci periode: data dan bukti tidak bisa diubah, ekspor reproducible; koreksi pasca-kunci dicatat sebagai
  revisi bernomor.

**Ekspor weekly plan — format dipertahankan.** Satu ekspor lama yang masih dipakai dan harus keluar sama
persis: TSV yang dibuka Excel, nama berkas `weekly-plan_<YYYY-MM-DD>.tsv` (tanggal Senin minggu itu).

Kolom, berurutan: `Project`, `Task`, `Execution Date`, `Priority`, `Is AdHoc`, `Carry Over`, `First Planned`,
`Blocker / Issue`, `Status`, `Done Date`. Aturan yang ikut dipertahankan:

- `Task` berisi judul saja — tanpa ID task.
- Isi: semua entri plan minggu itu, urut tanggal eksekusi lalu ID task.
- Ditambah baris pekerjaan yang **selesai tapi tidak pernah direncanakan** di minggu itu: `Blocker / Issue`
  diisi `Not planned`, `Status` diisi `Done`.
- `Done Date` hanya terisi kalau tanggal selesainya jatuh di dalam rentang Senin–Minggu minggu tersebut.
- Nilai `Is AdHoc` dan `Carry Over` berupa `Y`/`N`; tab dan baris baru di dalam teks dibersihkan.
- Minggu dipilih dari tanggal mana pun, lalu dinormalisasi ke Senin.
- Tambahan dari aplikasi baru: kolom `PIC` di akhir. Penambahan kecil seperti ini diterima — kalau tidak
  terpakai, kolomnya bisa dihapus atau disesuaikan manual di Excel.

### 5.12 Tetap jalan saat TaskMgr down — F1
- **Login cadangan tanpa masa berlaku** — kredensial tersimpan diperbarui setiap login sukses ke TaskMgr dan
  dipakai saat TaskMgr tidak merespons. Mode terbatas, ditandai jelas di layar.
- **Data lokal** — daftar task dan worklog periode berjalan disalin ke database aplikasi.
- **Tulis ditunda, bukan gagal** — isian masuk antrean keluar, dikirim saat layanan kembali.
- **Pemulihan tanpa input ulang** — begitu layanan hidup dan login berhasil, antrean tertunda dikirim
  otomatis (§5.5). Semua yang dikerjakan saat down tetap sampai.
- **Status terlihat** — banner menampilkan sinkron terakhir dan yang masih tertunda.

### 5.13 Dashboard & laporan — F2
- Pribadi: kelengkapan bulan ini, catatan menunggu verifikasi, POA minggu ini.
- Lead: kelengkapan tim per bulan, antrian review POA & bukti, worklog perlu ditinjau, periode siap dikunci.
- Halaman laporan: ringkasan periode, riwayat ekspor.

### 5.14 Notifikasi & audit — F2
- Pengingat: Senin isi plan, Jumat perbarui status, H-3 akhir bulan lengkapi catatan.
- Notifikasi Lead: bukti menunggu verifikasi, POA perlu review, worklog perlu ditinjau, periode siap dikunci.
- Kanal: email dan in-app; chat (Slack/WhatsApp) fase lanjut.
- Audit: perubahan status, PIC, backfill, ekspor (siapa, kapan, nilai lama dan baru).

### 5.15 Alur kerja harian yang dilayani
1. **Senin** — isi plan minggu ini (atau terima dari Lead) dengan PIC dan produk.
2. **Setiap hari** — isi worklog; aplikasi kirim ke TaskMgr, antrean yang tertunda menyusul saat pulih.
3. **Kapan saja ada issue di grup** — catat support; task, worklog, dan item POA dibuat sekaligus (§5.6).
4. **Kapan saja** — catat training/dokumentasi/sharing/code review beserta bukti.
5. **Jumat** — perbarui status plan; yang belum selesai dipindah ke minggu berikutnya.
6. **H-3 akhir bulan** — pengingat melengkapi catatan.
7. **Tanggal 1–3** — Lead verifikasi bukti, selesaikan antrian review, isi penilaian atasan.
8. **Paling lambat tanggal 5** — Lead kunci dan ekspor periode, unduh Odoo, cocokkan.
9. **Akhir kuartal/tahun** — ekspor periode panjang, diformat sesuai aturan KPI.

## 6. Peta layar

```
Login → Beranda (kelengkapan bulan ini, POA minggu ini, catatan menunggu verifikasi, tombol Catat Support)
        ├── Plan        POA mingguan: tabel editable, PIC, carry-over, item support otomatis
        ├── Worklog     isi jam, status kirim ke TaskMgr, entri perlu dicek
        ├── Catatan     form cepat + catatan saya + status verifikasi
        ├── Support     catat bantuan tanpa tiket → task + worklog otomatis
        ├── Cuti        pengajuan + tanda tangan Documenso
        ├── Laporan     ringkasan periode, ekspor Excel/CSV/JSON, riwayat ekspor
        ├── Verifikasi  (Lead) antrian bukti + POA perlu review
        ├── Penilaian   (Lead) form penilaian atasan bulanan
        ├── Karyawan    (Lead) master karyawan, level, tanggal masuk/keluar
        └── Periode     (Lead) backfill, kunci periode, ekspor, impor Odoo
```

## 7. Fase rilis

Live **sebelum Januari 2027** dengan jalur harian; sisanya menyusul.

| Tahap | Isi | Selesai bila |
| --- | --- | --- |
| **Day-1 (sebelum Januari)** | Login + fallback, master karyawan, taksonomi, Plan POA inline, Worklog ke TaskMgr, Support cepat, Catatan + bukti + verifikasi, backfill, ekspor bulanan | Tim bekerja harian dari aplikasi baru; support dan data Januari tercatat; uji matikan TaskMgr → isi → nyalakan → login → semua antrean masuk tanpa isi ulang |
| **F2 (sebelum tutup Q1)** | Impor unduhan Odoo untuk rekonsiliasi, klasifikasi bug/support & durasi, dashboard kelengkapan, kunci periode, notifikasi, cuti + Documenso | Data periode lengkap dan terkunci, bisa diekspor; cuti bertanda tangan digital |
| **F3 (setelahnya)** | Integrasi PR/MR Git, notifikasi chat, tren antar periode, layar audit | — |

Aplikasi lama tetap dipakai untuk yang belum dipindahkan sampai F2 stabil.

## 8. Yang dibawa dan yang tidak

| Dari `task-viewer` | Nasib |
| --- | --- |
| Login & sesi TaskMgr, proxy task | Dibawa + fallback saat TaskMgr down |
| Login cadangan (`known_users`) | Dibawa, tanpa masa berlaku, diperbarui tiap login sukses |
| Kirim worklog lewat form web (cookie + CSRF) | Dibawa apa adanya, karena tidak ada API worklog |
| Weekly Plan (sprint + tabel) | Konsep dibawa, disempurnakan (PIC wajib, POA tanpa tiket, inline); data lama tidak dimigrasikan |
| Ekspor weekly plan (TSV 10 kolom) | Dipertahankan persis, ditambah kolom PIC di akhir |
| Cuti + PDF + Documenso/DocuSeal | Dikembangkan ulang; konsep, template, dan konfigurasi dipakai lagi |
| Worklog AI, AI task builder | Tidak dibawa; dievaluasi setelah F2 |
| Statistik task, halaman Users | Digantikan dashboard dan master karyawan |
| Data plan/catatan/penilaian lama | Tidak dimigrasikan |
| SQLite | Diganti PostgreSQL |

## 9. Keputusan

Sudah diambil:

| # | Keputusan |
| --- | --- |
| 1 | Login tetap akun TaskMgr, **fallback tanpa masa berlaku**, diperbarui tiap login sukses |
| 2 | Tidak ada migrasi data lama; task disinkronkan ulang tahun depan, POA dll mulai dari nol |
| 3 | Live sebelum Januari untuk jalur harian; sisanya menyusul dan boleh di-backfill Lead |
| 4 | Cuti ikut pindah (development ulang, Documenso untuk tanda tangan) |
| 5 | Worklog diisi dari aplikasi dan dikirim **hanya ke TaskMgr**; Odoo tidak ditulis dari aplikasi |
| 6 | Role Viewer tidak dibuat; laporan diekspor Lead |
| 7 | Hasil penilaian tidak diimpor balik |
| 8 | Sinkronisasi task dibatasi produk terpilih, bukan semua produk TaskMgr |
| 9 | Atribut task support di-hardcode dulu, disesuaikan saat development melihat API TaskMgr |
| 10 | Penyelesaian di akhir dijamin: antrean tidak kedaluwarsa, terkirim otomatis setelah login ulang berhasil |
| 11 | Ekspor weekly plan dipertahankan formatnya (TSV, judul task tanpa ID); kolom tambahan seperti PIC boleh menyusul, penyesuaian manual diterima |
| 12 | TaskMgr tetap sistem pencatat task; aplikasi ini workspace harian + lapisan KPI, bukan task manager kedua |
| 13 | Status task milik TaskMgr; status plan dan status catatan adalah hal berbeda dan tidak ditampilkan sebagai satu kolom |
| 14 | Tidak ada task maupun nomor task lokal; saat TaskMgr mati yang disimpan adalah niat, task menyusul |
| 15 | Nama master disimpan sebagai kode dan diresolusi dari salinan; rujukan ke sistem lain lewat `external_refs` |
| 16 | Aplikasi lain berintegrasi hanya lewat API berversi + webhook, bukan lewat database |

Detail keputusan 12–16 dan batas sistemnya ada di [`integration-architecture.md`](integration-architecture.md).

Batasan teknis:

- Worklog tidak punya API dan tidak mengembalikan ID → anti dobel di sisi aplikasi, pengiriman tertunda butuh
  sesi pengguna yang valid (§5.5).
- Pembacaan worklog belum dipastikan tersedia; rekonsiliasi memakai unduhan Odoo di akhir periode.

Terbuka:

1. **Bentuk unduhan Odoo** — format dan kolom yang keluar, supaya impor rekonsiliasi bisa dirancang. Boleh
   menyusul selama masih F2.
2. **Kredensial & template Documenso** — token dan base URL sudah diambil dari `task-viewer/.env` ke `.env`
   aplikasi dan dites hidup (24 Des 2026); `DOCUMENSO_WEBHOOK_SECRET` belum ada. Template: `Form Cuti.xlsx`
   (lihat `leave-plan.md` §2, §8).

## 10. Risiko

- **TaskMgr sering down** — mitigasi jadi bagian desain (§5.12) dan harus diuji dengan mematikan akses TaskMgr.
- **Worklog tanpa API** — bergantung pada form web TaskMgr; perubahan halaman atau CSRF bisa memutus
  pengiriman. Jalur ini diisolasi di satu modul dan diberi tes yang menandai perubahan tak terduga.
- **Kegagalan ambigu saat kirim** — timeout bisa berarti terkirim atau tidak; tanpa ID balikan, entri ditandai
  "perlu dicek" dan diselesaikan pengguna (sudah ada / kirim ulang), bukan diulang otomatis.
- **Odoo dan aplikasi bisa berbeda** — dev yang mengisi langsung ke Odoo baru terlihat saat Lead mengunduh;
  selisihnya ditinjau, bukan diasumsikan salah satu benar.
- **Adopsi** — kalau pengisian merepotkan, data bolong. Form harus cepat, worklog nyaman, pengingat jalan.
- **Backfill** — dipakai menutup kekurangan, jadi penandaannya harus disiplin supaya laporan tetap jujur.
- **Dokumentasi personel** — level dan tanggal masuk/keluar hanya ada di aplikasi; Lead yang menjaga.

---

Berikutnya: setelah §9 dijawab, disusun dokumen rencana eksekusi (skema data, urutan slice, kriteria
penerimaan, pembagian kerja tim).
