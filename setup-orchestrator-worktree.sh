#!/usr/bin/env bash
# setup-orchestrator-worktree.sh <orch-name> <slice-branch> [base=main]
# Creates isolated git worktree for parallel orchestrator development

set -euo pipefail

ORCH_NAME="${1:-}"
SLICE_BRANCH="${2:-}"
BASE="${3:-main}"

if [[ -z "$ORCH_NAME" || -z "$SLICE_BRANCH" ]]; then
  echo "Usage: $0 <orch-name> <slice-branch> [base=main]"
  echo "Example: $0 orch-1-slice-3 slice/3-task-list"
  exit 1
fi

ROOT="$(git rev-parse --show-toplevel 2>/dev/null || echo ~/rust/example-app)"
WT_DIR="$ROOT/worktrees/$ORCH_NAME"

echo "🔧 Setting up worktree: $ORCH_NAME"
echo "   Branch: $SLICE_BRANCH (from $BASE)"
echo "   Path: $WT_DIR"

# Create worktree
if git -C "$ROOT" show-ref --verify --quiet "refs/heads/$SLICE_BRANCH"; then
  echo "   Branch exists, attaching worktree..."
  git -C "$ROOT" worktree add "$WT_DIR" "$SLICE_BRANCH"
else
  git -C "$ROOT" worktree add "$WT_DIR" -b "$SLICE_BRANCH" "$BASE"
fi

cd "$WT_DIR"

# Copy env template (from main repo root)
cp "$ROOT/.env.example" .env

# Install deps in parallel
echo "📦 Installing dependencies..."
(cargo fetch --locked) &
(npm ci) &
wait

# Set unique ports from orch name number
N=$(echo "$ORCH_NAME" | grep -oE '[0-9]+' | head -1)
N=${N:-1}
VITE_PORT=$((5170 + N))
APP_PORT=$((3000 + N))

echo "VITE_PORT=$VITE_PORT" >> .env
echo "APP_PORT=$APP_PORT" >> .env

# Ensure .env has required keys (TaskMgr etc)
if ! grep -q '^TASKMGR_' .env; then
  cat >> .env <<'EOF'

# TaskMgr Integration (fill from ~/www/task-mgr-mgr/task-viewer/.env)
TASKMGR_BASE_URL=http://localhost:8000
TASKMGR_SERVICE_USER=
TASKMGR_SERVICE_PASSWORD=
EOF
fi

echo ""
echo "✅ Worktree ready: $WT_DIR"
echo "   VITE_PORT=$VITE_PORT"
echo "   APP_PORT=$APP_PORT"
echo ""
echo "📋 For orchestrator brief, include:"
echo "   workspace: \"$WT_DIR\""
echo ""
echo "🚀 To start dev in this worktree:"
echo "   cd \"$WT_DIR\""
echo "   npm run dev        # Vite on port $VITE_PORT, Rust on port $APP_PORT"
echo "   npm run dev:queue  # Queue worker (separate terminal)"