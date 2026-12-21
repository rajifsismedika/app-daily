#!/usr/bin/env bash
# Deploy a bundle produced by deploy/build-release.sh. Run ON the server as root.
#   kpi-release /path/kpi-<id>-linux-arm64.tar.gz   (installed by install-server.sh; the .sha256 must sit next to it)
# Order: verify checksum -> unpack -> link shared storage -> migrate (NEW binary) -> flip symlink -> restart
#        -> poll /up -> on failure flip back and restart.
# Rollback restores CODE only. Migrations are forward-only, so every migration must stay compatible with the
# previous release (add columns/tables first; drop/rename in a later release).
set -euo pipefail

BASE=${KPI_BASE:-/opt/kpi}
ENV_FILE=${KPI_ENV_FILE:-/etc/kpi/kpi.env}
SERVICES=(kpi-web kpi-queue kpi-schedule)
KEEP=5

usage() { echo "usage: $0 <kpi-<id>-linux-arm64.tar.gz>" >&2; exit 2; }
[ $# -eq 1 ] && [ -f "$1" ] || usage
[ "$(id -u)" -eq 0 ] || { echo "run as root" >&2; exit 1; }
[ -r "$ENV_FILE" ] || { echo "missing $ENV_FILE (copy deploy/env.production.example and fill it)" >&2; exit 1; }

BUNDLE=$(readlink -f "$1")
FILE=$(basename "$BUNDLE")
ID=${FILE#kpi-}; ID=${ID%-linux-arm64.tar.gz}
[ -n "$ID" ] && [ "$ID" != "$FILE" ] || { echo "unexpected bundle name: $FILE" >&2; exit 1; }

REL=$BASE/releases/$ID
CURRENT=$BASE/current
PREVIOUS=$(readlink -f "$CURRENT" 2>/dev/null || true)
PORT=$(sed -n 's/^SERVER_PORT=\([0-9]*\).*/\1/p' "$ENV_FILE" | tail -1)
PORT=${PORT:-8000}

echo "==> Verify checksum"
[ -f "$BUNDLE.sha256" ] || { echo "missing $BUNDLE.sha256" >&2; exit 1; }
(cd "$(dirname "$BUNDLE")" && sha256sum -c "$FILE.sha256")

if [ "$PREVIOUS" = "$REL" ]; then echo "release $ID is already current" >&2; exit 1; fi

echo "==> Unpack to $REL"
mkdir -p "$BASE/releases" "$BASE/shared/storage/app" "$BASE/shared/storage/logs"
rm -rf "$REL.tmp" "$REL"
mkdir "$REL.tmp"
tar -xzf "$BUNDLE" -C "$REL.tmp" --strip-components=1
rm -rf "$REL.tmp/storage"
ln -s "$BASE/shared/storage" "$REL.tmp/storage"
chown -R root:root "$REL.tmp"; chmod -R go+rX "$REL.tmp"
chown kpi:kpi "$BASE/shared/storage" "$BASE/shared/storage/app" "$BASE/shared/storage/logs"
mv "$REL.tmp" "$REL"

run_as_app() {  # systemd parses the env file exactly like the services do; contents are never printed
  systemd-run --quiet --wait --pipe --collect -p User=kpi -p EnvironmentFile="$ENV_FILE" \
    -p WorkingDirectory="$REL" -p ReadWritePaths="$BASE/shared/storage" "$REL/kpi" "$@"
}

echo "==> Migrate with the new binary (forward-only)"
run_as_app migrate --force

flip() { ln -sfn "$1" "$CURRENT.new" && mv -Tf "$CURRENT.new" "$CURRENT"; }
restart() { systemctl restart "${SERVICES[@]}"; }

healthy() {
  for _ in $(seq 1 30); do
    curl -fsS -o /dev/null --max-time 2 "http://127.0.0.1:$PORT/up" && return 0
    sleep 1
  done
  return 1
}

echo "==> Switch current -> $ID and restart ${SERVICES[*]}"
flip "$REL"
restart

echo "==> Health check http://127.0.0.1:$PORT/up (up to 30s)"
if healthy && systemctl is-active --quiet "${SERVICES[@]}"; then
  echo "healthy: $ID"
else
  echo "UNHEALTHY after deploy of $ID" >&2
  if [ -n "$PREVIOUS" ] && [ -d "$PREVIOUS" ]; then
    echo "==> Rolling back code to $PREVIOUS (migrations are NOT reverted)" >&2
    flip "$PREVIOUS"; restart
    healthy && echo "rolled back; previous release is serving again" >&2 || echo "previous release is also unhealthy: check journalctl -u kpi-web" >&2
  else
    echo "no previous release to roll back to; check: journalctl -u kpi-web -n 100" >&2
  fi
  exit 1
fi

echo "==> Prune old releases (keep $KEEP)"
# shellcheck disable=SC2012
ls -1t "$BASE/releases" | grep -v '\.tmp$' | tail -n +$((KEEP + 1)) | while read -r old; do
  [ "$BASE/releases/$old" = "$(readlink -f "$CURRENT")" ] && continue
  [ "$BASE/releases/$old" = "$PREVIOUS" ] && continue
  rm -rf "${BASE:?}/releases/$old" && echo "removed $old"
done
echo "done"
