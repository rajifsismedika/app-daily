#!/usr/bin/env bash
# Build a linux/arm64 release bundle on this machine (Docker is only a build sandbox).
#   deploy/build-release.sh            # refuses a dirty tree
#   ALLOW_DIRTY=1 deploy/build-release.sh
# Output: dist/kpi-<id>-linux-arm64.tar.gz (+ .sha256)
# Base image ubuntu:22.04 => glibc 2.35 is the minimum on the server (Ubuntu 22.04+, Oracle Linux 9+).
set -euo pipefail

cd "$(dirname "$0")/.."
ROOT=$(pwd)

IMAGE=${IMAGE:-kpi-builder:ubuntu2204-arm64}
NODE_MAJOR=${NODE_MAJOR:-24}
RUST_TOOLCHAIN=${RUST_TOOLCHAIN:-stable}   # Cargo.toml needs rust-version >= 1.99
CACHE_PREFIX=${CACHE_PREFIX:-kpi-build}
BIN_NAME=${BIN_NAME:-example-app}   # [package] name in Cargo.toml

command -v docker >/dev/null || { echo "docker not found; see docs/deploy.md for the on-server build fallback" >&2; exit 1; }
docker info >/dev/null 2>&1 || { echo "Docker daemon is not running (start OrbStack/Docker Desktop)" >&2; exit 1; }

# Submodule/worktree entries under worktrees/ are not part of the app.
dirty=$(git status --porcelain -- . ':!worktrees' | wc -l | tr -d ' ')
if [ "$dirty" != "0" ] && [ "${ALLOW_DIRTY:-0}" != "1" ]; then
  echo "Working tree has $dirty uncommitted change(s). Commit them or run with ALLOW_DIRTY=1." >&2
  exit 1
fi

SHA=$(git rev-parse --short=12 HEAD)
[ "$dirty" != "0" ] && SHA="$SHA-dirty"
BUILD_DATE=$(date -u +%Y-%m-%dT%H:%M:%SZ)
NAME="kpi-$SHA-linux-arm64"

WORK=$(mktemp -d "${TMPDIR:-/tmp}/kpi-build.XXXXXX")
trap 'rm -rf "$WORK"' EXIT
mkdir -p "$WORK/src" "$ROOT/dist"

echo "==> Staging tracked + untracked-but-not-ignored files (no .env, worktrees, target, node_modules)"
git ls-files -z --cached --others --exclude-standard -- . ':!worktrees' ':!.orch-state' ':!.env' ':!.env.*' \
  | tar --null -T - -cf - | tar -xf - -C "$WORK/src"
[ ! -e "$WORK/src/.env" ] || { echo "refusing: .env ended up in the build context" >&2; exit 1; }

echo "==> Builder image $IMAGE (linux/arm64, ubuntu:22.04, node $NODE_MAJOR, rust $RUST_TOOLCHAIN)"
docker build --platform linux/arm64 -t "$IMAGE" - <<DOCKERFILE
FROM ubuntu:22.04
ENV DEBIAN_FRONTEND=noninteractive
RUN apt-get update && apt-get install -y --no-install-recommends \
      build-essential pkg-config cmake perl curl ca-certificates git xz-utils binutils file \
    && curl -fsSL https://deb.nodesource.com/setup_${NODE_MAJOR}.x | bash - \
    && apt-get install -y --no-install-recommends nodejs \
    && rm -rf /var/lib/apt/lists/*
ENV RUSTUP_HOME=/opt/rustup CARGO_HOME=/opt/cargo PATH=/opt/cargo/bin:\$PATH
RUN curl -fsSL https://sh.rustup.rs | sh -s -- -y --profile minimal --default-toolchain ${RUST_TOOLCHAIN}
DOCKERFILE

echo "==> Building inside the container (cargo/npm caches live in docker volumes ${CACHE_PREFIX}-*)"
docker run --rm --platform linux/arm64 \
  -v "$WORK/src:/input:ro" -v "$ROOT/dist:/out" \
  -v "${CACHE_PREFIX}-cargo-registry:/opt/cargo/registry" \
  -v "${CACHE_PREFIX}-cargo-target:/cache/target" \
  -v "${CACHE_PREFIX}-npm:/root/.npm" \
  -e CARGO_TARGET_DIR=/cache/target -e BIN_NAME="$BIN_NAME" -e NAME="$NAME" -e SHA="$SHA" -e BUILD_DATE="$BUILD_DATE" \
  -e HOST_UID="$(id -u)" -e HOST_GID="$(id -g)" \
  "$IMAGE" bash -euo pipefail -c '
    cp -a /input /work && cd /work
    npm ci --no-audit --no-fund
    npm run build
    cargo build --release --locked
    BIN=${BIN_NAME}
    B=/stage/$NAME
    mkdir -p "$B/public" "$B/resources/views" "$B/storage"
    install -m 0755 "/cache/target/release/$BIN" "$B/kpi"
    strip "$B/kpi"
    cp -a public/. "$B/public/"; rm -f "$B/public/hot"
    cp -a resources/views/. "$B/resources/views/"
    printf "commit=%s\nbuilt=%s\n" "$SHA" "$BUILD_DATE" > "$B/VERSION"
    tar -C /stage -czf "/out/$NAME.tar.gz" "$NAME"
    (cd /out && sha256sum "$NAME.tar.gz" > "$NAME.tar.gz.sha256")
    file "$B/kpi"
    objdump -T "$B/kpi" | grep -o "GLIBC_[0-9.]*" | sort -uV | tail -1 | sed "s/^/max glibc symbol: /"
    chown "$HOST_UID:$HOST_GID" "/out/$NAME.tar.gz" "/out/$NAME.tar.gz.sha256"
  '

echo "==> Done"
ls -lh "dist/$NAME.tar.gz" "dist/$NAME.tar.gz.sha256"
