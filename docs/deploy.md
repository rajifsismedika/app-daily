# Deploy: KPI app di Oracle Cloud (ARM64) — systemd + Nginx

Target: `https://team.sebelahwc.my.id`. Binary Rust biasa di bawah systemd (tanpa Docker di server), Nginx sebagai reverse proxy, Postgres sudah ada di server.
Semua file ada di `deploy/`. Tidak ada yang otomatis menyentuh server, DNS, atau Cloudflare.

> **JANGAN SENTUH `task.sebelahwc.my.id`.** Aplikasi lama dan server block Nginx-nya dibiarkan apa adanya. Untuk file baru, satu-satunya perintah Nginx yang boleh dijalankan adalah `nginx -t && systemctl reload nginx`. Jangan mengedit, memindah, atau menghapus block lama.

## Pre-flight checklist
- [ ] `uname -m` di server = `aarch64`; `ldd --version | head -1` glibc >= 2.34 (binary butuh simbol GLIBC_2.34; Ubuntu 22.04+ / Oracle Linux 9+ memenuhi).
- [ ] `nginx -v`, `psql --version`, Postgres menerima koneksi `127.0.0.1:5432`.
- [ ] `ss -ltnp | grep -E ':(80|443|8010)\b'`: port 8010 (default `SERVER_PORT`) bebas. Bila terpakai, ubah di `/etc/kpi/kpi.env` **dan** di `upstream kpi_web` pada conf Nginx.
- [ ] Oracle Cloud: VCN Security List / NSG **ingress 80 dan 443** terbuka; firewall host (`iptables`/`firewalld`/`ufw`) mengizinkan 80 dan 443. Port 80 wajib untuk ACME HTTP-01. Hanya 80/443 yang publik; web service hanya bind `127.0.0.1`.
- [ ] DNS `team.sebelahwc.my.id` → A `161.118.196.142` (saat ini DNS-only/abu-abu, tanpa AAAA).
- [ ] Rahasia siap (lihat "Hal yang belum dilakukan").

## Layanan yang wajib
- **PostgreSQL: wajib** (data, sesi, cache, antrean semuanya memakai driver `database`).
- **Valkey/Redis: tidak wajib.** `SESSION_DRIVER`, `CACHE_STORE`, `QUEUE_CONNECTION` = `database`; kode aplikasi tidak memakai Redis langsung. `REDIS_URL` hanya dibaca bila driver diganti ke `redis`. (Boot tanpa Valkey belum diuji dari sini.)
- Pengaturan AI disimpan di tabel DB `ai_configs`, bukan env.

## Layout runtime
Binary dijalankan dari direktori release (`WorkingDirectory=/opt/kpi/current`) yang berisi `public/` (termasuk `public/build/`), `resources/views/`, dan `storage/`. Migrasi sudah dikompilasi ke dalam binary (`database/` tidak perlu). `storage/` adalah symlink ke `/opt/kpi/shared/storage` (tidak hilang saat deploy; aplikasi tidak menyimpan upload, log ke stderr/journald). SSR tidak dipakai.

```
/opt/kpi/releases/<sha>/{kpi,public,resources/views,storage->shared,VERSION}
/opt/kpi/current -> releases/<sha>      /opt/kpi/shared/storage     /etc/kpi/kpi.env
```

## 1. Build bundle (di Mac)
```
deploy/build-release.sh                # tree harus bersih; ALLOW_DIRTY=1 untuk mengabaikan
```
Hasil: `dist/kpi-<sha>-linux-arm64.tar.gz` + `.sha256`. Build di Docker `linux/arm64` dengan `ubuntu:22.04` (glibc 2.35 = batas minimum server). Cache cargo/npm disimpan di volume Docker `kpi-build-*`. Bundle tidak berisi `.env`, `node_modules`, `target`, `.git`, `worktrees`, atau data `storage/`.

Fallback tanpa Docker: di server ARM, install Rust (>= 1.99) + Node (22/24), clone repo, `npm ci && npm run build && cargo build --release`, lalu susun direktori release secara manual sesuai layout di atas.

## 2. Setup server (sekali)
Salin folder `deploy/` ke server, lalu:
```
sudo deploy/install-server.sh --dry-run   # lihat dulu
sudo deploy/install-server.sh
```
Skrip membuat user `kpi`, direktori, unit systemd (enabled, belum start), `kpi-release`, dan conf Nginx **bootstrap HTTP-only** (karena sertifikat belum ada). Nginx tidak di-reload otomatis.

1. Database (jalankan sendiri di psql, pilih password sendiri):
   `CREATE ROLE kpi_app LOGIN PASSWORD '<password>'; CREATE DATABASE kpi OWNER kpi_app;`
2. `/etc/kpi/kpi.env` dari `/etc/kpi/kpi.env.example` (`chown root:kpi`, `chmod 0640`). Isi `APP_KEY`, `DATABASE_URL`, `TASKMGR_*`. Buat key dari bundle yang sudah di-unpack: `./kpi key:generate --show` (jangan di-commit).
3. `sudo nginx -t && sudo systemctl reload nginx`

## 3. TLS (default: Let's Encrypt di origin)
Record DNS saat ini **DNS-only**, jadi TLS berakhir di Nginx origin.
```
sudo certbot certonly --webroot -w /var/www/certbot -d team.sebelahwc.my.id
sudo deploy/install-server.sh          # sekarang memasang conf HTTPS penuh
sudo nginx -t && sudo systemctl reload nginx
systemctl list-timers | grep -i certbot   # pastikan timer renew aktif; uji: sudo certbot renew --dry-run
```
Pastikan block baru yang menang atas block app lama:
```
sudo nginx -T | grep -n server_name
curl --resolve team.sebelahwc.my.id:443:127.0.0.1 -k https://team.sebelahwc.my.id/up   # setelah deploy pertama: 200
```
`team.sebelahwc.my.id` harus muncul sebagai server_name tersendiri (conf kami tidak memakai `default_server`/catch-all). Respons 307/404 milik app lama berarti block baru belum termuat.

**Alternatif: Cloudflare proxied (awan oranye).** Setelah itu: (a) buat Origin Certificate di Cloudflare (SSL/TLS → Origin Server), simpan ke `/etc/ssl/cloudflare/team.sebelahwc.my.id.{pem,key}` (key `0600`), (b) di conf Nginx tukar dua baris `ssl_certificate*` ke jalur Origin (sudah ada, di-comment), (c) buka comment `include /etc/nginx/kpi/cloudflare-realip.conf;` setelah memverifikasi daftar IP di https://www.cloudflare.com/ips/ (daftar di file itu belum dijamin terbaru), (d) set Cloudflare SSL mode **Full (strict)**, (e) `nginx -t && systemctl reload nginx`. HSTS di conf di-comment: aktifkan hanya setelah HTTPS terbukti jalan.

## 4. Deploy pertama
```
scp ...   # salin bundle + .sha256 ke server (manual, oleh Anda)
sudo kpi-release /path/kpi-<sha>-linux-arm64.tar.gz
```
`kpi-release`: cek checksum → unpack → link storage → `migrate --force` dengan binary baru → ganti symlink `current` secara atomik → restart `kpi-web kpi-queue kpi-schedule` → poll `GET http://127.0.0.1:<port>/up` (≤30 dtk) → bila gagal otomatis kembali ke release sebelumnya. Menyimpan 5 release terakhir.

Lalu (sesuai `docs/design/day1-cutover-guide.md`), sebagai user `kpi` dengan env yang sama:
```
sudo systemd-run --quiet --wait --pipe -p User=kpi -p EnvironmentFile=/etc/kpi/kpi.env \
  -p WorkingDirectory=/opt/kpi/current -p ReadWritePaths=/opt/kpi/shared/storage \
  /opt/kpi/current/kpi taskmgr:pull-master
# idem: taskmgr:pull-users, lalu:  users:role <username> lead   (user pertama = Lead)
```

## 5. Smoke test
```
curl -I https://team.sebelahwc.my.id/up        # 200
curl -sI https://team.sebelahwc.my.id/login    # 200, cookie sesi bertanda Secure
systemctl status kpi-web kpi-queue kpi-schedule
```
Buka `/login` di browser dan login sebagai Lead.

## 6. Rilis rutin
`deploy/build-release.sh` → salin bundle → `sudo kpi-release <bundle>`. Worker dan scheduler menjalankan kode hasil kompilasi, jadi ketiga service selalu di-restart (sudah dilakukan skrip). `schedule:interrupt` tidak perlu: jadwal saat ini hanya tugas per jam (`src/console/mod.rs`, tidak ada tugas sub-menit).

Scheduler: dokumentasi framework menyarankan cron `schedule:run` tiap menit; kami memakai `schedule:work` (long-running) di `kpi-schedule.service` agar seragam dengan skrip dev. Alternatif cron: nonaktifkan service itu dan jalankan `* * * * * cd /opt/kpi/current && ./kpi schedule:run` sebagai user `kpi` (dengan env file).

## 7. Rollback
Otomatis bila `/up` gagal saat rilis. Manual: `sudo ln -sfn /opt/kpi/releases/<sha-lama> /opt/kpi/current.new && sudo mv -Tf /opt/kpi/current.new /opt/kpi/current && sudo systemctl restart kpi-web kpi-queue kpi-schedule`.
**Rollback hanya mengembalikan kode.** Migrasi forward-only tidak di-revert, jadi tiap migrasi harus kompatibel dengan release sebelumnya (tambah dulu, hapus/ganti nama di rilis berikutnya).

## 8. Backup & restore
Timer harian `kpi-backup.timer` (02:30) menjalankan `pg_dump -Fc` ke `/var/backups/kpi` (simpan 14), password lewat `PGPASSFILE` sementara.
```
systemctl list-timers kpi-backup.timer; sudo systemctl start kpi-backup.service; ls -lh /var/backups/kpi
# uji restore ke DB sementara (bukan produksi):
sudo -u postgres createdb kpi_restore_test
sudo -u postgres pg_restore -d kpi_restore_test /var/backups/kpi/<file>.dump && sudo -u postgres dropdb kpi_restore_test
```
Salin backup ke luar server secara berkala (belum diotomasi).

## 9. Log
```
journalctl -u kpi-web -f       journalctl -u kpi-queue -f       journalctl -u kpi-schedule -f
journalctl -u kpi-backup -n 50
```
Env file tidak pernah dicetak oleh skrip. Nilai env terkait server: `SERVER_SHUTDOWN_TIMEOUT=20` < `TimeoutStopSec=30`; `SERVER_IDLE_TIMEOUT=75` > keepalive upstream Nginx (60s); opsional `SERVER_MAX_CONNECTIONS`, `SERVER_BODY_TIMEOUT`. `proxy_read_timeout` Nginx 330 dtk karena generasi AI memakai timeout 300 dtk.

## Perubahan kode untuk produksi
`src/app.rs` + `src/config/services.rs`: `middleware.try_trust_proxies(TRUSTED_PROXIES)` dengan default loopback (`127.0.0.1/32,::1/128`) supaya `request.ip()` dan URL https benar di belakang Nginx. Tidak melemahkan auth/CSRF; header `X-Forwarded-*` dari selain proxy tepercaya tetap dibuang. Nginx menimpa `X-Forwarded-For` dengan `$remote_addr` (IP klien asli, dan diganti `CF-Connecting-IP` bila real-ip Cloudflare aktif).

## 10. Fitur Cuti (PDF + tanda tangan Documenso)
Satu kali di server, sebelum rilis yang memuat fitur ini:
```
sudo apt install -y libreoffice-calc fonts-liberation fonts-crosextra-carlito   # soffice + font (Calibri -> Carlito)
sudo install -d -m 0750 -o kpi -g kpi /opt/kpi/shared/templates /opt/kpi/shared/storage/leave
sudo install -m 0640 -o kpi -g kpi "Form Cuti.xlsx" /opt/kpi/shared/templates/
```
Isi `DOCUMENSO_*` dan `LEAVE_*` di `/etc/kpi/kpi.env` (lihat `deploy/env.production.example`), lalu rilis.

Uji dengan sandbox yang sama dengan service (unit memakai `ProtectHome`, `ProtectSystem=strict`, `PrivateTmp`):
```
sudo systemd-run --quiet --wait --pipe -p User=kpi -p ProtectHome=true -p ProtectSystem=strict -p PrivateTmp=true \
  -p ReadWritePaths=/opt/kpi/shared/storage -p WorkingDirectory=/opt/kpi/shared/storage/leave \
  soffice -env:UserInstallation=file:///opt/kpi/shared/storage/leave/probe --headless --convert-to pdf \
  --outdir /opt/kpi/shared/storage/leave "/opt/kpi/shared/templates/Form Cuti.xlsx"
```
Gagal di sini berarti PDF akan gagal di aplikasi. Perbaiki (mis. `Environment=HOME=/opt/kpi/shared/storage` di unit) sebelum lanjut.

Webhook: di Documenso (Settings -> Webhooks) daftarkan `https://team.sebelahwc.my.id/api/v1/webhooks/documenso`, event `DOCUMENT_SIGNED`, `DOCUMENT_COMPLETED`, `DOCUMENT_REJECTED`, `DOCUMENT_CANCELLED`, dan secret yang sama dengan `DOCUMENSO_WEBHOOK_SECRET`. Webhook hanya pemicu: aplikasi lalu menanyakan status asli ke Documenso, jadi event ganda atau terlewat tidak merusak data. Jaring pengaman: `leave:reconcile` jalan tiap 15 menit lewat `kpi-schedule` (jalankan manual: `kpi leave:reconcile`).

Email undangan tanda tangan: selama `MAIL_MAILER=log`, Documenso yang mengirim (atas nama pemilik API token). Begitu `MAIL_MAILER` diisi mailer sungguhan (beserta `MAIL_FROM_ADDRESS`), aplikasi yang mengirim atas nama pemohon dan undangan Documenso dimatikan untuk pengajuan baru. Event `DOCUMENT_SIGNED` memicu undangan ke penanda tangan berikutnya; tanpa itu undangan menunggu `leave:reconcile`.

Backup: `pg_dump` tidak mencakup PDF. Salin `/opt/kpi/shared/storage/leave` bersama backup DB (PDF bertanda tangan juga bisa diunduh ulang dari Documenso selama envelope-nya ada).

## Hal yang belum dilakukan (sengaja manual)
- Mengisi `/etc/kpi/kpi.env`: `APP_KEY` baru, password DB, `TASKMGR_SERVICE_USER/PASSWORD`.
- Membuat role/database Postgres (SQL dicetak oleh `install-server.sh`, tidak dijalankan).
- Membuka ingress Oracle 80/443 dan firewall host.
- Sertifikat (certbot atau Cloudflare Origin Cert), dan keputusan proxied/DNS-only di Cloudflare.
- Menyalin bundle ke server, `nginx -t && systemctl reload nginx`, deploy pertama, `taskmgr:pull-*`, `users:role <username> lead`, login pertama.
- Mengaktifkan HSTS setelah HTTPS terkonfirmasi; offsite copy backup.
