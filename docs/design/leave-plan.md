# Fitur Cuti + Tanda Tangan Digital — Rencana Realisasi (F2)

Status: **rencana siap dikerjakan, belum ada kode.** Dokumen ini serah-terima untuk developer berikutnya.
Otoritas lain yang tetap mengikat: `kpi-app-overview.md` §5.9, `integration-architecture.md`,
`kpi-app-execution-plan.md` §3–4 (skema + aturan wajib). Skill proyek: `kpi-app-conventions`,
`database-and-models`, `auth-and-authorization`, `queues-and-workflows`, `testing-laravel-rust-apps`.

## 1. Tujuan dan batas

Karyawan mengajukan cuti, menunjuk pengganti, mendelegasikan tugas (Form PTK), lalu dokumen PDF dikirim ke
Documenso untuk ditandatangani. Status tanda tangan kembali lewat webhook.

Di luar lingkup v1 (jangan dikerjakan tanpa keputusan baru): saldo/kuota cuti, kalender tim, integrasi dengan
penilaian KPI, persetujuan berjenjang di dalam aplikasi, DocuSeal.

Aturan yang mengikat (dari `integration-architecture.md`):
- Documenso = sistem eksternal untuk tanda tangan. Klien dan DTO-nya hanya di `src/integration/signing/`.
- Penulisan ke Documenso dicoba inline; gagal → baris `integration_outbox` tetap `pending`, job mengulang.
  Input user tidak boleh hilang.
- Rujukan envelope lewat `external_refs` (`system='documenso'`), **bukan** kolom `documenso_id`.
- Master (jenis cuti, departemen, jabatan) disimpan sebagai kode, nama diresolusi saat render.
- Webhook masuk lewat `/api/v1/...`, bukan lewat basis data.

## 2. Bahan yang sudah ada (legacy `~/www/task-mgr-mgr/task-viewer`)

Dibangun ulang dari konsep, bukan disalin.

| Bahan | Lokasi legacy | Dipakai untuk |
| --- | --- | --- |
| Alur envelope | `server/services/documenso.js` | `POST {base}/envelope/create` (multipart: `payload` JSON + `files`), lalu `POST {base}/envelope/distribute` `{envelopeId}` |
| Rute cuti | `server/routes/ext/leave.js` | Daftar field wajib, status `DRAFT → PENDING_SIGNATURE → COMPLETED/DECLINED` |
| Pembuat PDF | `server/services/generate_leave_documents.py` | Isi sel template xlsx → PDF (LibreOffice). Peta sel (G8, O8, G26 …) ada di skrip ini |
| Template | `task-viewer/storage/Form Cuti.xlsx` (240 KB, sheet "Form Cuti SIM" + "FORM PTK") | Formulir resmi; **tidak dimasukkan ke git** |
| UI | `src/pages/LeavePage.vue` | Isian profil + formulir + daftar |

Payload envelope legacy (`externalId: "leave-<id>"`, `signingOrder: SEQUENTIAL`):
penanda tangan 1 = pemohon (halaman 1, posisi x12 y82, lebar 25, tinggi 6), penanda tangan 2 = pengganti
(halaman 2 / Form PTK, x38 y82, 25×6). Subjek `Tanda tangan Form Cuti #<id>`.

Temuan yang harus diputuskan (lihat §8): blok tanda tangan di PDF punya empat kotak — Atasan Langsung, Pemohon,
Head of Divisi, CEO/COO/CTO — tetapi legacy hanya mengirim dua penanda tangan digital (pemohon + pengganti).
Atasan langsung hanya tercetak namanya; dua kotak lain diisi HR manual. Webhook legacy memakai bentuk payload
**DocuSeal** (`event_type`, `external_id`) dan tidak pernah disesuaikan untuk Documenso — **bagian webhook harus
dibangun baru**.

## 3. Kunci Documenso

Sudah diambil dari `task-viewer/.env` ke `.env` aplikasi ini (gitignored): `SIGNING_PROVIDER=documenso`,
`DOCUMENSO_API_BASE=https://sign.sebelahwc.my.id/api/v2`, `DOCUMENSO_API_TOKEN`. Token sudah dites hidup
(`GET {base}/envelope?perPage=1` → 200, 24 Des 2026).

- `DOCUMENSO_WEBHOOK_SECRET` **belum ada** di legacy. Buat webhook di Documenso (Settings → Webhooks) ke
  `https://team.sebelahwc.my.id/api/v1/webhooks/documenso` dengan secret baru, lalu simpan di `.env` lokal dan
  `/etc/kpi/kpi.env` di server (oracle).
- Produksi: tambahkan tiga variabel yang sama ke `/etc/kpi/kpi.env`, restart `kpi-web`, `kpi-queue`.
- Jangan commit nilai token; `.env.example` hanya berisi nama + komentar.
- Token yang sama juga dipakai aplikasi lama; bila aplikasi lama dimatikan, pertimbangkan token khusus app ini.

## 4. Skema data (usulan; sesuaikan dengan konvensi migrasi di `database/migrations/`)

Karyawan masih di tabel `users` (pemisahan `employees` baru di S7). Semua rujukan orang memakai `users.id`.

**employee_profiles** (data formulir; 1:1 dengan karyawan) — `id`, `employee_id` (unik), `full_name`, `gender`
(male/female), `nip`, `birth_place`, `birth_date`, `address`, `phone`, `office_phone`, `office_email`,
`department_code`, `position_code`, `default_supervisor_id` (nullable → users), `timestamps`.
Kode departemen dan jabatan mengikuti opsi di template (Management, HRD, Finance & Accounting, IT. Dev./Developer,
IT. Product, IT. Ops. Support, IT. Innovation Dev., Bisnis & Marketing, Software Dev., Design, Mobile Apps.,
IT Hospital Core; jabatan CEO, CTO, SPV/Koordinator, Senior Staf).

**leave_requests** — `id`, `employee_id`, `supervisor_id`, `replacement_id`, `leave_type`
(annual/maternity/marriage/sick/other), `start_date`, `end_date`, `total_days`, `return_date`, `notes`,
`destination`, `status` (draft/sending/pending_signature/completed/declined/cancelled/failed),
`document_path` (PDF terbaru), `signed_document_path` (nullable), `submitted_at`, `completed_at`,
`last_error`, `timestamps`. Snapshot profil saat diajukan disimpan di `profile_snapshot` (jsonb) supaya PDF lama
tidak berubah bila profil diedit.

**leave_handover_tasks** (Form PTK) — `id`, `leave_request_id`, `position`, `description`, `due_date`.
Bukan task TaskMgr; hanya narasi pendelegasian di formulir.

Rujukan envelope: `external_refs` dengan `entity_type='leave_request'`, `system='documenso'`, `external_id` =
envelope id, `external_url`. Tambahkan `leave_request` ke daftar `entity_type` yang sah.

Audit: `audit_events` untuk submit, cancel, completed, declined (aktor = karyawan atau `system`).
Antrean keluar: `integration_outbox` dengan `system='documenso'`, `event_type='leave.submitted'`.

## 5. Struktur kode

- `src/models/leave_request.rs`, `employee_profile.rs` — model + factory + policy di berkas yang sama.
- `src/actions/leave.rs` — `create_draft`, `update_draft`, `render_document`, `submit`, `cancel`,
  `apply_signing_event`. Handler dan job memanggil ini; tidak ada logika bisnis di handler.
- `src/integration/signing/` — `mod.rs` (trait `SigningProvider`: `create_and_send`, `fetch_status`,
  `download_signed`), `documenso.rs` (klien + DTO privat). Bila Documenso diganti, hanya folder ini berubah.
- `src/http/handlers/leave.rs` (CRUD cuti: `index`, `create`, `store`, `show`, `edit`, `update`),
  sub-resource `leave_submissions.rs` (kirim) dan `leave_documents.rs` (pratinjau/unduh PDF),
  `profile.rs` (profil formulir), `api/webhooks.rs` (webhook Documenso).
- `src/actions/leave_document.rs` — pembuat PDF (lihat §6).
- Job `SubmitLeaveJob` (queue `default`) di `queues-and-workflows`; ulang saat Documenso tidak terjangkau.
- Frontend: `resources/js/pages/Leave/{Index,Create,Edit,Show}.vue`, `Profile/Edit.vue`; menu "Cuti" di AppLayout.
- Izin: `leave.request` (semua karyawan, lihat/ubah miliknya), `leave.manage` (Lead: lihat semua, batalkan).
  Policy mengembalikan `deny_as_not_found` agar keberadaan data milik orang lain tidak terbongkar.
  Daftarkan di `src/actions/roles.rs` (katalog + role Lead + Anggota) dan jalankan `roles:sync` saat deploy.

## 6. Pembuatan PDF — keputusan teknis

Legacy: Python `openpyxl` mengisi `Form Cuti.xlsx`, LibreOffice mengubah ke PDF. Di oracle `soffice` sudah
terpasang (`/usr/bin/soffice`, aarch64). Opsi:

1. **(Disarankan setelah spike)** Isi template di Rust (`umya-spreadsheet`) lalu `soffice --headless
   --convert-to pdf` lewat `tokio::process`. Tanpa Python di server. Risiko: pustaka bisa merusak format
   tertentu (sel gabungan, teks kaya). Spike 0,5 hari: bandingkan PDF hasil Rust dengan PDF legacy.
2. Port skrip Python apa adanya, dijalankan sebagai subproses. Paling cepat, tapi menambah dependensi
   Python + `openpyxl` di server dan di CI.
3. PDF murni dari kode (tanpa template). Hilang kemiripan dengan formulir resmi; tidak disarankan.

Template: simpan di luar git, path lewat env `LEAVE_TEMPLATE_PATH`, simpan keluaran di `LEAVE_STORAGE_DIR`
(`storage/` lokal, nama berkas dibuat sistem). Tambahkan keduanya ke `.env.example` dan ke langkah deploy.
Tes tidak boleh memanggil `soffice`; bungkus di balik fungsi/trait yang bisa diganti di tes.

## 7. Urutan slice dan kriteria penerimaan

Estimasi orang-hari; kerjakan berurutan, tiap slice lulus `cargo test`, `cargo clippy --all-targets`,
`npm run types:check` dan `npm run check` sebelum lanjut.

**L0 — Spike PDF + kontrak Documenso (1)** · Pilih opsi §6; kirim satu dokumen uji ke Documenso (akun uji) dan
catat bentuk respons sebenarnya (`id` envelope, nama event webhook, nama header secret).
*Selesai bila:* ada PDF sampel yang sebanding dengan legacy dan catatan kontrak Documenso ditulis di dokumen ini
(§9). Tanpa webhook secret, cukup `fetch_status` manual.

**L1 — Profil formulir + draf cuti (3)** · Migrasi `employee_profiles`, `leave_requests`, `leave_handover_tasks`;
halaman profil; CRUD draf (validasi: tanggal selesai ≥ mulai, `return_date` > `end_date`, pengganti ≠ pemohon,
pengganti dan atasan = karyawan aktif); izin `leave.request`/`leave.manage` + `roles:sync`.
*Selesai bila:* tes membuktikan pemohon hanya melihat/ubah miliknya, Lead melihat semua, Anggota lain mendapat
404, validasi menolak data buruk, dan draf `sent` tidak bisa diedit lagi.

**L2 — Pratinjau PDF (2)** · `render_document` dari draf + snapshot profil; endpoint pratinjau dan unduh.
*Selesai bila:* PDF terbentuk untuk data contoh, bidang template terisi sesuai peta sel, dan tes dengan pembuat
PDF palsu membuktikan jalur berhasil/gagal.

**L3 — Kirim ke Documenso (3)** · `SigningProvider` + klien Documenso; `submit` membuat `integration_outbox`
`leave.submitted`, mencoba inline; sukses → `pending_signature` + `external_refs`; gagal → outbox `pending` dan
`SubmitLeaveJob` mengulang; kirim ganda tidak membuat envelope kedua (kunci: `externalId = leave-<id>` + cek
`external_refs`).
*Selesai bila:* tes HTTP palsu membuktikan (a) sukses, (b) Documenso mati → status tetap `sending`, antrean
`pending`, input tidak hilang, (c) retry berhasil tanpa duplikat, (d) email penanda tangan diambil dari profil.

**L4 — Webhook + dokumen bertanda tangan (2)** · `POST /api/v1/webhooks/documenso`: verifikasi secret
(konstan-waktu), cocokkan lewat `externalId`/`external_refs`, idempoten (event yang sama dua kali tidak mengubah
dua kali), ubah status, unduh PDF bertanda tangan saat selesai, tulis `audit_events`. Perintah `leave:reconcile`
menarik status envelope yang masih `pending_signature` (jaring pengaman bila webhook terlewat), dijadwalkan.
*Selesai bila:* tes: secret salah → 401, event selesai → `completed` + berkas tersimpan, event ditolak →
`declined`, event berulang aman, rekonsiliasi memperbaiki status yang tertinggal.

**L5 — UI daftar + status + batalkan (2)** · Halaman `/leave` (filter status, milik saya / semua untuk Lead),
detail dengan tautan Documenso dan unduh PDF, batalkan draf/menunggu (memanggil pembatalan di Documenso bila
tersedia), banner kegagalan kirim + tombol coba lagi.
*Selesai bila:* tes halaman + tampilan manual di browser untuk Lead dan Anggota.

**L6 — Deploy + serah (1)** · Env di `/etc/kpi/kpi.env`, template di server, `roles:sync`, webhook terdaftar di
Documenso, panduan singkat pengguna, `docs/progress.md` diperbarui.
*Selesai bila:* satu pengajuan nyata (akun uji) lewat draf → PDF → envelope → tanda tangan → `completed`.

Total ±14 orang-hari. Urutan kerja satu orang: L0 → L1 → L2 → L3 → L4 → L5 → L6.

## 8. Keputusan terbuka (jawab sebelum L0 selesai)

1. **Siapa penanda tangan digital?** Legacy: pemohon lalu pengganti. Haruskah atasan langsung ikut sebagai
   penanda tangan ke-3 (urutan: pemohon → pengganti → atasan)? Dua kotak lain (Head of Divisi, CEO) tetap
   manual oleh HR atau juga digital?
2. **Saldo cuti** — dilacak di aplikasi atau tidak (v1 mengasumsikan tidak)?
3. **Pengganti dan atasan** — wajib karyawan aktif di aplikasi (disarankan), atau boleh email bebas seperti
   legacy? Email penanda tangan diambil dari profil; siapa yang mengisinya bila kosong?
4. **Opsi PDF** (§6) setelah spike.
5. **Template** — apakah `Form Cuti.xlsx` yang ada final? Jenis cuti "Yang Lain" butuh isian teks?
6. **Notifikasi** — email/chat ke atasan dan HR saat diajukan/selesai (F2 menyebut notifikasi; belum dirancang).
7. Webhook Documenso: nama event dan header secret yang dipakai instans `sign.sebelahwc.my.id` (cek di L0).

## 9. Catatan kontrak Documenso (diverifikasi 24 Des 2026, instans `sign.sebelahwc.my.id`)

Uji nyata dengan PDF hasil `leave_document` (envelope uji sudah dibatalkan + dihapus):

- `POST {base}/envelope/create` (multipart: `payload` JSON + `files`) -> `200 {"id":"envelope_..."}`. Recipient dan field bisa
  dikirim sekaligus di `payload.recipients[].fields[]` (`identifier`, `type:"SIGNATURE"`, `page`, `positionX/Y`, `width`,
  `height` dalam **persen halaman**, asal kiri-atas). Status awal `DRAFT`, `sendStatus: NOT_SENT`.
- `payload.meta.distributionMethod: "NONE"` **mematikan email**: setelah `distribute`, semua recipient tetap `NOT_SENT`.
  Aplikasi sendiri yang menampilkan/mengirim tautan. `meta.signingOrder: "SEQUENTIAL"` + `recipients[].signingOrder` didukung.
- `POST {base}/envelope/distribute {"envelopeId"}` -> `200 {"success":true,"id":..., "recipients":[{id,name,email,token,role,
  signingOrder,signingUrl}]}`; `signingUrl = https://sign.sebelahwc.my.id/sign/<token>`. Status envelope jadi `PENDING`.
  `GET /envelope/{id}` juga mengembalikan `recipients[].token` (jadi tautan bisa dibangun ulang bila respons hilang).
- Tautan `/sign/<token>` bertipe bearer. Tautan penanda tangan ke-2 sudah terbuka (HTTP 200) sebelum ke-1 menandatangani;
  urutan dijaga di sisi tanda-tangan, bukan di akses halaman. Tampilkan tautan hanya ke pemiliknya.
- `POST /envelope/cancel {"envelopeId","reason"}` -> `{"success":true}` (status `CANCELLED`); `POST /envelope/delete` ->
  `{"success":true}` (soft: `GET` masih mengembalikan envelope berstatus `CANCELLED`).
- `documentMeta` memuat: `signingOrder, distributionMethod, subject, message, timezone, dateFormat, redirectUrl,
  typedSignatureEnabled, uploadSignatureEnabled, drawSignatureEnabled, allowDictateNextSigner, emailSettings, ...`.
- Setelah semua menandatangani, envelope tetap `PENDING` sampai Documenso selesai menyegel dokumen (job di server
  Documenso). `GET /envelope/item/{itemId}/download?version=signed` hanya valid saat `COMPLETED`; `version=pending`
  sudah memuat tanda tangan (diverifikasi: kotak jatuh di frame yang benar).
- Webhook (dokumentasi resmi): `POST` JSON `{ "event": "DOCUMENT_COMPLETED", "payload": { "envelopeId": "envelope_...",
  "status", "recipients": [...] }, "createdAt", "webhookEndpoint" }`; header `X-Documenso-Secret` berisi secret polos
  (tanpa HMAC). Event: `DOCUMENT_CREATED/SENT/OPENED/SIGNED/COMPLETED/REJECTED/CANCELLED`. Implementasi kami memakai
  webhook hanya sebagai pemicu lalu mengambil status asli lewat API (`actions::leave_signing::reconcile`).
- Email penanda tangan boleh sama pada dua peran (diuji); pencocokan penanda tangan memakai urutan tanda tangan /
  id recipient, bukan email.

### Peta kotak tanda tangan (persen halaman, A4 hasil `fit_to_page`; diukur dari PDF contoh, +-2 pt)

| Penanda tangan | Hal. | positionX | positionY | width | height |
| --- | --- | --- | --- | --- | --- |
| Atasan Langsung (Form Cuti) | 1 | 5.4 | 70.7 | 14.6 | 5.1 |
| Pemohon Cuti (Form Cuti) | 1 | 26.4 | 70.7 | 14.6 | 5.1 |
| Karyawan Cuti (Form PTK) | 2 | 8.4 | 75.4 | 18.1 | 7.7 |
| Karyawan yang Didelegasikan (Form PTK) | 2 | 28.0 | 75.4 | 20.2 | 7.7 |

Ukur ulang bila template atau skala cetak berubah.

## 10. Serah-terima: cara memulai

1. Baca urutan: `docs/progress.md` → `kpi-app-overview.md` §5.9 → dokumen ini → `integration-architecture.md`.
2. Pastikan `.env` berisi tiga variabel Documenso (sudah diisi; jangan dikomit) dan `cargo test` hijau.
   Catatan: tes `task_actions::dev_done_by_someone_else_is_rejected_and_a_lead_may_proceed` sudah gagal sebelum
   pekerjaan ini (bukan regresi).
3. Mulai dari L0. Gunakan skill proyek yang disebut di atas; deploy memakai `deploy/build-release.sh` (tree harus
   bersih) lalu `sudo kpi-release` di host `oracle` (lihat `docs/deploy.md`).
4. Setiap slice: tes dulu untuk perilaku (HTTP palsu untuk Documenso), perbarui `docs/progress.md`, jangan
   menambah kolom `<sistem>_id`, jangan membaca Documenso dari halaman (hanya dari salinan lokal).

### Prompt siap tempel untuk L1

> Kerjakan slice L1 dari `docs/design/leave-plan.md`: migrasi `employee_profiles`, `leave_requests`,
> `leave_handover_tasks`, model + policy, izin `leave.request`/`leave.manage` di `src/actions/roles.rs`, halaman
> profil dan CRUD draf cuti (`Leave/*.vue`). Ikuti skill `database-and-models`, `auth-and-authorization`,
> `validation-and-input`. Tanpa integrasi Documenso/PDF. Selesai bila kriteria L1 terpenuhi dan `cargo test`,
> `cargo clippy --all-targets`, `npm run types:check` hijau; perbarui `docs/progress.md`.
