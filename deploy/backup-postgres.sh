#!/usr/bin/env bash
# Daily pg_dump -Fc of the KPI database. DATABASE_URL is read from the env file; the password goes through a
# temporary 0600 PGPASSFILE, never the command line or logs. Keeps the newest 14 dumps.
set -euo pipefail

ENV_FILE=${KPI_ENV_FILE:-/etc/kpi/kpi.env}
DEST=${KPI_BACKUP_DIR:-/var/backups/kpi}
KEEP=14

url=$(sed -n 's/^DATABASE_URL=//p' "$ENV_FILE" | tail -1 | tr -d "\"'")
re='^postgres(ql)?://([^:@/]+)(:([^@]*))?@([^:/?]+)(:([0-9]+))?/([^?]+)'
[[ $url =~ $re ]] || { echo "DATABASE_URL in $ENV_FILE is not a postgres:// URL" >&2; exit 1; }
user=${BASH_REMATCH[2]}; pass=${BASH_REMATCH[4]}; host=${BASH_REMATCH[5]}
port=${BASH_REMATCH[7]:-5432}; db=${BASH_REMATCH[8]}
pass=$(printf '%b' "${pass//%/\\x}")   # percent-decode

umask 077
out=""
mkdir -p "$DEST"
passfile=$(mktemp)
trap 'rm -f "$passfile" "$out.partial"' EXIT
esc=${pass//\\/\\\\}; esc=${esc//:/\\:}
printf '%s:%s:%s:%s:%s\n' "$host" "$port" "$db" "$user" "$esc" > "$passfile"

out="$DEST/kpi-$(date -u +%Y%m%dT%H%M%SZ).dump"
PGPASSFILE=$passfile pg_dump -Fc -h "$host" -p "$port" -U "$user" -d "$db" -f "$out.partial"
mv "$out.partial" "$out"
echo "backup written: $out ($(du -h "$out" | cut -f1))"

# shellcheck disable=SC2012
ls -1t "$DEST"/kpi-*.dump | tail -n +$((KEEP + 1)) | while read -r old; do rm -f "$old"; echo "pruned $old"; done
