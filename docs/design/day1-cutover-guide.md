# Panduan Cutover Day-1

Satu halaman untuk tim: urutan yang harus lulus sebelum KPI Tim Developer dipakai penuh.
Cek kesiapan kapan saja dengan `cargo run -- kpi:cutover` atau buka `/cutover` (Lead).

## 1. Tarik master TaskMgr

1. `cargo run -- taskmgr:pull-master` menarik produk dan modul.
2. Buka `/products`, pastikan produk tim muncul.

## 2. Hubungkan akun dan tarik karyawan

1. `cargo run -- taskmgr:pull-users` menyimpan username TaskMgr tiap karyawan.
2. Beri peran: `cargo run -- users:role <username> anggota` atau `lead`.
3. Setiap anggota masuk sekali memakai akun TaskMgr-nya.

## 3. Pilih produk tim

1. Buka `/products`, tandai produk yang dikerjakan tim sebagai Sync.
2. Tekan Sync (atau `/products/batch-sync`) untuk menarik task ke mirror lokal.

## 4. Uji tulis saat TaskMgr mati

1. Saat TaskMgr tidak bisa dihubungi, worklog tetap tersimpan dan masuk antrean.
2. Setelah TaskMgr hidup: login ulang, lalu tekan Kirim di `/worklogs` (`POST /worklogs/flush`).
3. Entri yang perlu dicek manual tampil di `/worklogs` dan bisa di-resolve di sana.

## 5. Latihan harian

1. Isi rencana minggu ini di `/plans`.
2. Ambil task di `/tasks`, catat worklog dari halaman task.
3. Catat permintaan bantuan di `/supports`, bukti kerja di `/notes`.

## 6. Penilaian bulanan dan backfill

1. Isi penilaian di `/assessments` untuk periode berjalan.
2. Lengkapi hari yang terlewat lewat `/backfill` (plan, worklog, penilaian).

## 7. Ekspor periode dan kunci

1. Buka `/periods`, unduh CSV atau JSON periode berjalan.
2. Periksa hasilnya, lalu tekan Kunci periode. Bulan terkunci menolak semua tulisan.

## 8. Serah terima dan kontak

1. `cargo run -- kpi:cutover` harus berakhir dengan kode keluar `0` (semua `[OK]`).
2. Panduan ini disimpan bersama aplikasi; tanya Lead tim bila ada item yang tetap `[BELUM]`.

## Arti item di checklist

| Item | Lulus bila |
| --- | --- |
| `employees` | Ada akun dengan username TaskMgr (hasil `taskmgr:pull-users`). |
| `products` | Mirror produk terisi. |
| `modules` | Mirror modul terisi. |
| `weekly_plan` | Ada plan item untuk minggu berjalan. |
| `worklog` | Ada entri worklog dan tidak ada outbox berstatus `needs_check`. |
| `support` | Ada tiket support tercatat. |
| `notes` | Ada catatan berstatus `verified`. |
| `assessments` | Ada penilaian untuk bulan berjalan. |
| `period_export` | Ada satu baris `export_runs`. |

## Bila item BELUM

- `employees`: jalankan `taskmgr:pull-users`, lalu `users:role`.
- `products` / `modules`: jalankan `taskmgr:pull-master`; bila tetap kosong, periksa koneksi TaskMgr.
- `weekly_plan`: minta karyawan mengisi `/plans` minggu ini.
- `worklog`: minta satu worklog dicatat; bila ada yang "gagal", buka `/worklogs` dan resolve.
- `support` / `notes`: minta anggota mencatat satu support dan Lead memverifikasi satu catatan.
- `assessments`: isi `/assessments` untuk bulan berjalan.
- `period_export`: unduh sekali dari `/periods`.
