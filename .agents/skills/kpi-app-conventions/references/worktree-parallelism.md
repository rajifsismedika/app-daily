# Worktree-Based Parallelism for laravel-rust

## Preferred entry point: `./orch`

```bash
cd ~/rust/example-app
./orch start 3-task-list      # create/reuse worktree + open orchestrator session inside it
./orch start 4-task-detail    # second terminal, runs in parallel
./orch list                   # worktrees, branches, PIDs
./orch status 3-task-list     # JSON state
./orch clean 3-task-list      # remove worktree + branch after the PR merges
```

If the slice already has a live session, `orch start` forks `slice/<slug>-parallel-<ts>` in a new
worktree instead of sharing one. Never share a worktree between two sessions.

## Procedure: Create Worktree for Parallel Orchestrator

**Run once per orchestrator** (script at the repo root, `./setup-orchestrator-worktree.sh`; `orch` calls it):

```bash
cd ~/rust/example-app
./setup-orchestrator-worktree.sh <orch-name> <slice-branch> [base=main]
```

**Example:**
```bash
./setup-orchestrator-worktree.sh orch-1-slice-3 slice/3-task-list
./setup-orchestrator-worktree.sh orch-2-slice-4 slice/4-task-detail
```

Script does: git worktree add, copy `.env.example`, `cargo fetch --locked`, `npm ci`, assign unique `VITE_PORT`/`APP_PORT`.

## Procedure: Run Orchestrator Session

```bash
# Terminal per orchestrator
cd ~/rust/example-app/worktrees/orch-1-slice-3
hermes --profile laravel-rust-orch
```

## Procedure: Delegate Worker to Worktree

In `delegate_task` brief context, include:
```
WORKSPACE: /Users/rajifafif/rust/example-app/worktrees/orch-1-slice-3
OUTCOME: ...
CONTEXT: ...
```
Worker runs all commands (`cargo test`, `npm run check`, etc.) inside that path.

## Procedure: Run Dev Servers in Parallel

```bash
# Worktree 1
cd ~/rust/example-app/worktrees/orch-1-slice-3
npm run dev   # Vite:5171, Rust:3001

# Worktree 2 (separate terminal)
cd ~/rust/example-app/worktrees/orch-2-slice-4
npm run dev   # Vite:5172, Rust:3002
```

## Coordination Rules

| Concern | Rule |
|---------|------|
| **Migrations** | Only ONE slice creates new migration file. Others run `cargo run -- migrate` to apply. |
| **Progress tracking** | `docs/progress.md` lives in MAIN repo only. Orchestrator updates after PR merge. |
| **Shared DB** | Dev DB (OrbStack `kpi-postgres`) is shared. Forward-only migrations = safe. |
| **Secrets** | `.env` per worktree (copied from `.env.example`). Never commit. |
| **Queue worker** | `npm run dev:queue -- --queue=sync,default` in each worktree if needed. |
| **Merge** | Push worktree branch → PR to `main` → CI gate → merge → delete worktree. |
| **Main checkout isolation** | **Worktrees must never write to the main checkout**. Each orchestrator's session and workers must run exclusively inside their worktree path. A stray `git reset`, `cargo clean`, or file write in the main repo will discard other slices' uncommitted WIP. Verify by running `git status --short` in the main repo after parallel sessions start — it should show only the current session's untracked files, never a clean status when WIP was present. |

## Cleanup

```bash
git -C ~/rust/example-app worktree remove worktrees/orch-1-slice-3
git branch -d slice/3-task-list
```

## Troubleshooting

| Issue | Fix |
|-------|-----|
| `cargo fetch` fails | Check network, or run `cargo fetch` in main repo first |
| Port conflict | Ensure unique `VITE_PORT` / `APP_PORT` per worktree |
| DB migration error | Run `cargo run -- migrate` in worktree; check `kpi-postgres` running |
| `npm run dev` hangs | Kill stale nodemon: `pkill -f target/debug/example-app` |
| Worker says "permission denied" | Brief must include `workspace: /abs/path/to/worktree` |