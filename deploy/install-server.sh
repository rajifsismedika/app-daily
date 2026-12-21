#!/usr/bin/env bash
# One-time (idempotent) server preparation. Run ON the server as root from a checkout/copy of deploy/:
#   sudo deploy/install-server.sh [--dry-run]
# It does NOT reload nginx, start services, create the database, or write secrets.
set -euo pipefail

DRY=0
case "${1:-}" in
  --dry-run) DRY=1 ;;
  "") ;;
  *) echo "usage: $0 [--dry-run]" >&2; exit 2 ;;
esac
[ "$DRY" = 1 ] || [ "$(id -u)" -eq 0 ] || { echo "run as root (or use --dry-run)" >&2; exit 1; }

HERE=$(cd "$(dirname "$0")" && pwd)
HOST=team.sebelahwc.my.id

run() { echo "+ $*"; [ "$DRY" = 1 ] || "$@"; }
say() { echo "==> $*"; }

say "System user kpi (no login)"
if id kpi >/dev/null 2>&1; then echo "exists"; else
  run useradd --system --home-dir /opt/kpi --shell /usr/sbin/nologin kpi
fi

say "Directories"
run install -d -m 0755 /opt/kpi /opt/kpi/releases
run install -d -m 0750 -o kpi -g kpi /opt/kpi/shared /opt/kpi/shared/storage /opt/kpi/shared/storage/app /opt/kpi/shared/storage/logs
run install -d -m 0750 -o root -g kpi /etc/kpi
run install -d -m 0700 /var/backups/kpi
run install -d -m 0755 /var/www/certbot

say "Helper scripts -> /usr/local/sbin"
run install -m 0755 "$HERE/release.sh" /usr/local/sbin/kpi-release
run install -m 0755 "$HERE/backup-postgres.sh" /usr/local/sbin/kpi-backup-postgres

say "Env template -> /etc/kpi/kpi.env.example (kpi.env itself is yours to create)"
run install -m 0640 -o root -g kpi "$HERE/env.production.example" /etc/kpi/kpi.env.example

say "systemd units"
for unit in kpi-web.service kpi-queue.service kpi-schedule.service kpi-backup.service kpi-backup.timer; do
  run install -m 0644 "$HERE/systemd/$unit" "/etc/systemd/system/$unit"
done
run systemctl daemon-reload
run systemctl enable kpi-web.service kpi-queue.service kpi-schedule.service
run systemctl enable --now kpi-backup.timer
echo "(web/queue/schedule are enabled but not started: the first run of kpi-release starts them; the backup timer runs now)"

say "nginx files (nginx is NOT reloaded)"
run install -d -m 0755 /etc/nginx/kpi
run install -m 0644 "$HERE/nginx/cloudflare-realip.conf" /etc/nginx/kpi/cloudflare-realip.conf
if [ -d /etc/nginx/sites-available ] && [ -d /etc/nginx/sites-enabled ]; then
  target=/etc/nginx/sites-available/$HOST.conf; link=/etc/nginx/sites-enabled/$HOST.conf
else
  target=/etc/nginx/conf.d/$HOST.conf; link=""
fi
if [ -f "/etc/letsencrypt/live/$HOST/fullchain.pem" ]; then
  echo "certificate found: installing the full HTTPS config"
  run install -m 0644 "$HERE/nginx/$HOST.conf" "$target"
else
  echo "no certificate yet: installing the HTTP-only bootstrap config (re-run this script after certbot)"
  run install -m 0644 "$HERE/nginx/$HOST.bootstrap.conf" "$target"
fi
[ -z "$link" ] || run ln -sfn "$target" "$link"

cat <<EOF

==> Next steps (nothing below was executed)

1. Create the database role + database. Run in psql as a PostgreSQL superuser, choosing the password yourself:
     sudo -u postgres psql
     CREATE ROLE kpi_app LOGIN PASSWORD '<choose-a-strong-password>';
     CREATE DATABASE kpi OWNER kpi_app;

2. Create /etc/kpi/kpi.env from /etc/kpi/kpi.env.example (chown root:kpi, chmod 0640). Fill APP_KEY with
   the output of a bundle's "kpi key:generate --show", DATABASE_URL, TASKMGR_*.

3. Validate nginx, then reload (only these two commands for the new file; do not touch the old app's block):
     nginx -t && systemctl reload nginx

4. Issue the certificate (Let's Encrypt, webroot), then re-run this script and reload nginx again:
     certbot certonly --webroot -w /var/www/certbot -d $HOST
     $0 && nginx -t && systemctl reload nginx

5. Deploy the first bundle:  kpi-release /path/to/kpi-<id>-linux-arm64.tar.gz
EOF
