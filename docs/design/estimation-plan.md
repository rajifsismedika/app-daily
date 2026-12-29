# Rencana: Estimasi Jam per Task

## Alur

1. Senin: Lead menyusun weekly plan; estimasi boleh diisi saat itu atau belakangan.
2. Lead mengunci minggu dan memberi tahu developer di luar aplikasi.
3. Developer mengisi estimasinya.
4. Developer mencatat worklog harian.
5. Permintaan ad-hoc lewat Lead: Lead membuat task lalu memasukkannya ke plan.

## Aturan

- Satuan hanya **jam**, dibandingkan dengan total jam worklog. Hanya disimpan lokal, tidak pernah dikirim ke TaskMgr, dan tidak memakai `complexityCode`.
- Opsional. Rentang: lebih dari 0 sampai **200 jam**, maksimal 2 desimal (task lebih besar harus dipecah).
- Dua estimasi independen per task: developer dan Lead. **POA memakai estimasi Lead.** Tidak ada fallback ke angka developer ("belum diestimasi Lead").
- Estimasi menempel pada task (`system` + `external_id`), bukan minggu; carry over tidak mengubahnya.
- Developer mengisi sekali lalu terkunci. Hanya `estimates.manage` yang boleh merevisi (termasuk estimasi Lead), dengan alasan wajib.
- Riwayat append-only (`task_estimate_revisions`): nilai lama, baru, alasan, pelaku, waktu. Nilai awal (`initial_hours`) tidak pernah ditimpa.
- Developer hanya melihat estimasi dan worklog miliknya. Estimasi Lead, riwayat, dan saran AI tidak dikirim ke props/JSON-nya (ditegakkan server).
- Developer hanya boleh mengestimasi task yang ia pegang (`taken_by_user_id` atau `pre_assigned_user_id` = id TaskMgr-nya).
- **Reassignment:** estimasi milik developer, bukan task-holder. Developer baru mengisi estimasinya sendiri; estimasi developer lama tetap tersimpan, tetap terlihat olehnya dan oleh Lead, dan tetap dapat direvisi Lead.
- Kolom estimasi di Plan mengikuti task, bukan pemilik baris: Lead melihat estimasi semua developer beserta namanya; developer hanya miliknya.
- Baris plan tanpa link task TaskMgr tidak bisa diestimasi.
- Total worklog = worklog yang tertaut ke task dan tidak `cancelled` (Lead: semua orang; developer: miliknya).

## Izin

`estimates.manage` ada di `AppRole::Lead`. Setelah deploy jalankan `laravel roles:sync`. Perintah itu mengembalikan semua peran ke default kode (menimpa editan di halaman Peran & Izin); alternatifnya, centang izin baru di halaman tersebut.

## AI Task Builder

Usulan menampilkan "Estimasi Lead (jam)" yang terisi dari saran AI (maks. 40 jam), bisa diubah atau dikosongkan. Hanya pemegang `estimates.manage`. Disimpan setelah task TaskMgr benar-benar terbuat (termasuk lewat retry antrean), beserta saran AI; slot Lead hanya terisi sekali sehingga retry tidak menduplikasi.

## Slice

1. Estimasi (model, izin, panel task, Plan). — dikerjakan
2. Estimasi Lead dari AI Task Builder. — dikerjakan
3. Kunci weekly plan + label Rencana/Tambahan. — belum
4. Rekap estimasi Lead vs estimasi developer vs worklog. — belum
