---
name: kpi-app-conventions
description: "Project conventions for the KPI Tim Developer app: TaskMgr integration, task-list UI (filter bar, task tree), Plan POA, AI modules, Inertia v3 + Vue 3 specifics. Use when working in this repo on TaskMgr mirrors, /tasks pages, plans, worklogs, or any Vue page."
version: 1.0.0
---

# KPI Tim Developer — project conventions

Repo-specific reference for this app (`~/rust/example-app`). The general laravel-rust workflow lives in the
`laravel-rust-feature-delivery` skill; exact crate APIs come from `.agents/skills/writing-laravel-rust-apps` and the
installed docs. Load this whenever a slice touches TaskMgr mirrors, the task list UI, plans, worklogs, AI modules, or
the Inertia/Vue frontend.

## TaskMgr integration quick reference

This app mirrors TaskMgr (the system of record for tasks/products/accounts). Key patterns that cost time when missed:

| Area | Pattern | Why it matters |
|------|---------|----------------|
| Auth | Service account JWT via `POST /api/v1/auth/login` → cache `accessToken` (TTL 20 min). Config `api_token: Option<String>` so absence doesn't break boot. | No static `TASKMGR_API_TOKEN` exists in env; the viewer repo uses the same service account. |
| Products API | `GET /api/v1/master/products` → **array** (not wrapped). Identity = `code`. No `category` field. | Guessed DTOs used `productCode`/`category` → deserialized empty, page stayed empty. |
| Tasks API | `GET /api/v1/tasks?product=<code>&page=1&pageSize=100` → `{items,total,page,pageSize}`. Id = `taskID`. Optional timestamps absent when unset. | Wrong params (`productCode=`, `limit=`) + wrong wrapper (`data: []`) → 0 rows silently. |
| Queue | Jobs on `queue = "sync"` **require** `queue:work --queue=sync,default`. `npm run dev:queue` must include the flag. | Missing flag leaves runs at `running` forever; looks like sync bug but worker never picked them. |
| Upsert key | `tasks_cache` unique on `(system, external_id)` where `system='taskmgr'`, `external_id=taskID`. | Prevents duplicates on re-sync; idempotent on retry. |
| Assignee filter | Directory from `users` table (`taskmgr_user_id`, `taskmgr_username`) — global, edited at `/employees`, refreshed only by `cargo run -- taskmgr:pull-users` (NOT on login). | Keeps UI names consistent; no per-user rename. A mirror refreshed only by hand silently ages — see the "Assigned in TaskMgr but the app says Unassigned" row. |
| Multi-value params | Comma-separated only: `?product=A,B&status=X,Y`. Repeated params (`?product=A&product=B`) lose all but last. | Framework parses query string into single value per key. |
| `sync_runs` scope | `scope` column (`catalog` or `product`) + nullable `product_code`. List pull = `scope='catalog', product_code=NULL`. | Avoids sentinel key; clear semantics; same table for both sync types. |
| External refs | Single `external_refs` table with `link`/`ref_of` helpers. Never add `<system>_id` columns to domain tables. | Integration architecture §2 binding; keeps schema clean. |
| Mirror is read-only | Pages read local mirror only. Writes attempt inline, falling back to outbox + queued job when the remote system is unreachable. | TaskMgr remains system of record; local never overwrites. |
| Worklog | No API. The web cookie comes from a **second** form login (`POST {base}/auth/login`, urlencoded, no CSRF) → `taskmgn_session` + `taskmgn_csrf`; send the csrf cookie back as `X-CSRF-Token` (double-submit), then POST the form to `/tasks/:id/worklogs`. Keep cookie+csrf per user in the **cache** (encrypted, `taskmgr:web_session:{user_id}`) — a queued job has no `Session`. | Token-only clients can never write worklogs; session-in-cache is the only store a job can read. Detail: `references/external-integration-mirror.md` §11. |
| Task detail | `GET /api/v1/tasks/{id}` returns only an **acknowledgement** (`{status,message,principal,action,method,path,allowedActions,receivedAt}`) — never a task object. Fetch the task with `GET /api/v1/tasks?search=<external_id>&pageSize=5` and pick the item whose `taskID` matches exactly; `search` is fuzzy (matches code, title/description, attachment names, links), so `items[0]` can be a near miss. Discussion: `GET /api/v1/tasks/{id}/discussion?limit=100` → `{taskID,total,loaded,limit,items[{authorUserID,authorDisplayName,text,createdAt,mentions[]}]}`; a `503` means TaskMgr has no discussion backend wired, so render an empty thread, not an error. Use `Section<TaskMgr>` injection like worklogs. | Building the detail call on `/tasks/{id}` yields an empty panel with no error — the endpoint answers 200 with metadata about the request, not the task. Fields the list item really carries: `description`, `notes`, `priorityCode`, `complexityCode`, `iterationCount`, `firstLaneRole`, `branchSource`, `tags`, `links`, `jamURLs/jamLabels/jamActuals/jamExpecteds`, `attachments`, `reportedByUserID`, `discussionCount`, plus every stage timestamp. Empty fields are omitted from the JSON, so every one needs `#[serde(default)]` + `Option`. **Approved exception to "Mirror is read-only"**: this fetch runs live inside the request (user product decision) — do not move it behind the outbox, and a 200 with `available:false` + a message is its failure contract so the panel keeps the mirrored fields. |
| Modules master | `GET /api/v1/master/modules` → array `{code,name,productCode,parentCode,level,active}`; codes globally unique. Mirror into a local `modules` table during the product-master pull (`fetch_products` + `fetch_modules` behind `products::pull_master`). | `POST /api/v1/tasks` **requires** `moduleCode`, so no task-creating feature works without the module mirror. |
| Create task (general) | `POST /api/v1/tasks` required: `title`, `productCode`, `moduleCode`, `priorityCode`; optional `description`, `typeCode`, `severityCode`, `preAssignedUserID`. `src/integration/taskmgr/create.rs` hardcodes the support payload (`isSupport=true`, `isAdHoc=true`, fixed type/priority) — add a general `NewTask` shape (no support fields) rather than overloading the support one. | AI Task Builder approves rows with `{title, description, productCode, moduleCode, typeCode, priorityCode, severityCode?}` and creates each via outbox + `sync` queue job. Port notes: `references/ai-task-builder.md`. |
| Master users | `GET /api/v1/master/users` → `[{id, displayName, username, role, active}]`. Pull into `users` table matching on `taskmgr_user_id=id`. Only set `name` on create (preserve manual edits). | Powers assignee filter with names instead of raw IDs; shared directory. |
| Employee directory | `GET /api/employees` → `[{id, name, taskmgr_user_id, taskmgr_username}]`. Active users with `taskmgr_user_id` set. | Powers assignee popover with names; global shared directory edited at `/employees`. |
| Filter option lists | Scope every option list to the user's CURRENT selection (pass the selected product codes, not all synced codes) and resolve display names server-side from the mirror into `{code, name}` pairs — mirror the existing `ProductOption` shape. | Options leaking in from unselected products, and raw UUIDs in the Assignee chip, are both "the filter bar lies" bugs the user reports directly. Task assignee IDs frequently do NOT resolve to a `users.taskmgr_user_id`, so fall back to showing the code as the label instead of dropping the row. |
| "Assigned in TaskMgr but the app says Unassigned" | Almost always stale master data, not a sync bug. Diagnose with two queries before touching code: `select count(*), count(taskmgr_user_id) from users;` and the set difference between `coalesce(taken_by_user_id,pre_assigned_user_id)` in `tasks_cache` and `users.taskmgr_user_id`. Cross-check the misses against the live `GET /api/v1/master/users` (they are usually present and `active:true`). Then refresh the mirror with `cargo run -- taskmgr:pull-users` (`src/console/taskmgr.rs`, wraps `pull_master_users`). | `taken_by_user_id` is populated correctly by the product sync; the name lookup is what fails. A product sync never syncs users, and the only trigger used to be a permission-gated button on `/employees`, so the mirror silently ages. Measured here: TaskMgr had 70 active users against 43 local rows, and 292 of 896 assigned tasks in one product rendered as Unassigned. Never let a fallback label conflate the two states — a row with an owner you cannot name must show the id, not "Unassigned"; reserve "Unassigned" for rows with neither id. |

Keep this table updated when the upstream contract changes.

## Task list UI conventions

**Filter UI convention (this project)**: cross-product lists use a chip + popover filter bar (`TaskFilterBar.vue`): each chip (Produk, Status, Assignee, Tanggal) opens a popover with search + checkbox list; badges show selection counts; date range with validation; sort dropdown. Every change merges into the URL query string (`router.get` with `preserveState/preserveScroll/replace`). Multi-value = comma-separated (`?product=A,B`). Repeated params lose all but last. Per-product page reuses the same component with `mode="local"` + `locked-product`. Port capability parity, not pixels.

### Hierarchical tree rendering (no pagination)

When a list has parent/child relationships (e.g. tasks with subtasks), **remove pagination** and return all filtered tasks (`get()` instead of `paginate(PAGE_SIZE)`). The frontend builds the tree from the flat list and flattens it with depth for table rendering. See `references/inertia-vue-patterns.md` §11 for the complete pattern.

**Parent inclusion filtering (tree integrity):**

When filtering a hierarchical list server-side, parents of matching children must be included in the result set, otherwise children become orphaned roots. Pattern:

```rust
// 1. Get all tasks for selected products
let all_tasks = TaskCache::query()
    .filter(TaskCache::product_code.is_in(product_codes))
    .order_by(TaskCache::created_at.desc())
    .order_by(TaskCache::id.desc())
    .get()
    .await?;

// 2. Apply filters to get matching tasks
let filtered_tasks = apply_filters(&filters, &all_tasks)?;

// 3. Include parent tasks of matching children (recursively)
let tasks_with_parents = include_parent_tasks(&filtered_tasks, &all_tasks)?;
```

```rust
fn include_parent_tasks(matching: &[TaskCache], all_tasks: &[TaskCache]) -> Result<Vec<TaskCache>> {
    let mut included: HashSet<String> = matching.iter().map(|t| t.external_id.clone()).collect();
    let mut queue: Vec<String> = matching.iter().map(|t| t.external_id.clone()).collect();
    let task_map: HashMap<String, &TaskCache> = all_tasks.iter().map(|t| (t.external_id.clone(), t)).collect();

    while let Some(external_id) = queue.pop() {
        if let Some(task) = task_map.get(&external_id) {
            if let Some(parent_id) = &task.parent_external_id {
                if included.insert(parent_id.clone()) {
                    queue.push(parent_id.clone());
                }
            }
        }
    }

    // Preserve original sort order
    Ok(all_tasks
        .iter()
        .filter(|t| included.contains(&t.external_id))
        .cloned()
        .collect())
}
```

`apply_filters` is an in-memory reimplementation of the SQL conditions, so it drifts silently. Mirror `task_conditions` exactly: an empty status selection excludes `DELETED`, the `__unassigned__` sentinel matches rows with neither `taken_by_user_id` nor `pre_assigned_user_id`, and the search haystack covers the same columns the SQL `contains` does. When you change one, change both in the same commit.

**Why:** Without parent inclusion, a child task matching a status filter but whose parent doesn't match would appear as a root, breaking the visual hierarchy. The Excel-style behaviour (parent stays as a container for visible children) is a rendering concern, but the parent must exist in the dataset first.

**Keep this filtering on the server.** The obvious shortcut is to return every task and filter in the browser (the reference app does exactly that), but on the cross-product list that breaks the bookmarkable query-string URLs and turns every existing filter feature test red. Parent inclusion on the server gets the same visible result with the page contract intact. Client-side filtering stays legitimate only for the single-product page that already holds its list in memory — see `references/inertia-vue-patterns.md` §12.

**Testing note:** Backend returns flat list sorted by `created_at` desc (child may appear before parent). Frontend computed `flatTaskTree` reorders for display. Tests checking raw Inertia props will see server order, not display order — use `.satisfies()` with a custom predicate to verify both parent and child exist with correct `parent_external_id` links, or test the frontend computed property directly via integration test.


## Plans (POA)

Weekly POA patterns (week normalization, carry-over idempotency, unplanned-done query, legacy TSV export) are collected in `references/plan-poa-patterns.md`.

### "Tambah ke Plan" from task detail

- Endpoint: `POST /plans/from-task/{task_external_id}` creates a plan item from a TaskMgr task.
- Week (`week`) is required, normalized to Monday server-side, default = this week.
- Exec date (`exec_date`) is **optional**, default **empty** — developer fills when they actually work on the task.
- Helper text: "Opsional — isi kapan developer mau kerjakan (kosong = belum tentu)".
- Duplicate check via `external_refs` (same task + same week) → 409 with existing plan item.
- Links `external_refs` with `meta.source=from_task`.

## Frontend: Inertia v3 + Vue 3 (this project)

- Pages are single-file `.vue` components under `resources/js/pages/`; layout `resources/js/layouts/AppLayout.vue` wired via `createInertiaApp` with the `layout` option.
- Shared props typed in `resources/js/types/inertia.d.ts` augmenting `InertiaConfig.sharedPageProps` — not in a React-style global.d.ts.
- **Page titles are set server-side** with `head::merge(Head::new().title(..))` inside the handler, NOT via a `<Head>` component in the client.
- `npm run dev` uses nodemon for Rust (full restart on `.rs` changes) + Vite HMR for frontend only.
- Typecheck: `npm run types:check` → `vue-tsc --noEmit`. Lint/format: `npm run check` (vp check). Build: `npm run build` (vp build).
- `vue-tsc` pinned to `~3.3` because of Vite Plus peer; `vp check` needs `types/vue-shims.d.ts` for `.vue` imports from `.ts`.
- `@inertiajs/vite` and `@inertiajs/vue3` must be the same version; if `@inertiajs/core` duplicates, `InertiaConfig` augmentation is not read (props type `{}`). Check `npm ls @inertiajs/core`.

### Form and page components

Every page shares one look. Build new pages from `resources/js/components/ui/`; the components carry their own style, so pass no styling classes (only layout ones such as `w-40` or `flex-1`). Never use a native `<select>` or `<input type="date">`.

| Need | Use |
| --- | --- |
| Label, required star, hint, error | `<FormField label="Produk" required :error="errors.product_code">` around the control |
| Select | `<SelectMenu v-model="form.x" :options="[{ value, label }]" placeholder="Pilih produk" required />` |
| Date (model is ISO `YYYY-MM-DD`) | `<DateInput v-model="form.x" required />` |
| Text, number, month | `<BaseInput v-model="form.x" type="number" />` |
| Long text | `<BaseTextarea v-model="form.x" rows="3" />` |
| Dialog with a form | `<BaseDialog :open="show" title="Tambah" size="lg" @close="show = false">` |
| Button | `<BaseButton variant="secondary">`; for a link, `class="ui-btn ui-btn-secondary"` |
| Card, table head | `class="ui-card"`, `class="ui-thead"` |

`variant="filter"` (above a list) and `size="sm"` (inside a table row) work on SelectMenu, DateInput and BaseInput. To change the look everywhere, edit the `ui-*` classes in `resources/css/app.css`.

**Reusable Vue patterns** (localStorage persistence, computed "selected first" sort, backend enrichment → frontend interface sync, reactive Set multi-select, chip+popover filter bar) are collected in `references/inertia-vue-patterns.md`.

## Project-specific pitfalls

- **Multi-orchestrator worktrees must never touch the main checkout**. When running parallel orchestrators via git worktrees, ensure each orchestrator's `terminal.cwd` / worker `workspace` points ONLY to its worktree. If an orchestrator's session or workers accidentally run commands in the main repo (e.g. `git reset`, `cargo clean`, or any write), they can discard uncommitted WIP from other slices. Verify isolation by checking `git status --short` in the main repo after each parallel session starts; it should show only the expected untracked files from that session's slice, never a clean status when you had WIP.
- **Multi-orchestrator conflict detection at session start**: Before any dispatch, run `git worktree list`, `git reflog -5`, and `git status --short` in the main repo. If another session has active worktrees on the same repo, it may reset the main checkout (discarding tracked WIP) while leaving untracked files intact. Detect this early and coordinate (pause the other session or work in a dedicated worktree) instead of losing hours of work.

  **Session isolation verification checklist** (run in the main repo before dispatching workers):
  ```sh
  git worktree list          # list active worktrees
  git reflog -5              # recent HEAD movements (look for "reset: moving to HEAD")
  git status --short         # should show only YOUR slice's untracked files, never clean when you had WIP
  ```
  If `git reflog` shows `reset: moving to HEAD` entries not from you, another session has rewound the main checkout. Untracked files (new migrations, models, handlers) survive; tracked file changes are lost. Pause the other session or move your work to a worktree before proceeding.
- **TaskMgr writes must always go through outbox + queue job for resilience**. When creating TaskMgr tasks (support, AI-approved, manual), never call the HTTP client inline from the handler. Use the `integration_outbox` table with `event_type` (e.g. `support.published`, `ai.task_created`), dispatch a job (`PublishSupportJob`, `ApproveAiTaskJob`) on `queue = "sync"` with retries/backoff. The job calls the `TaskCreator` trait; on `Unreachable` it retries; on `Rejected`/`Unknown` it marks failed without retry. This mirrors `src/actions/support.rs::PublishSupportJob`. AI task approval must follow the same pattern, not inline calls.

## References

- `references/external-integration-mirror.md` — TaskMgr mirror/integration patterns (auth, upsert, worklog session, outbox).
- `references/plan-poa-patterns.md` — weekly POA normalisation, carry-over idempotency, TSV export.
- `references/inertia-vue-patterns.md` — Vue 3 patterns used by this app (localStorage, computed sorts, chip+popover filter bar, tree rendering).
- `references/worktree-parallelism.md` — running parallel orchestrators in git worktrees for this repo.
- `references/ai-integration.md`, `references/ai-task-builder.md` — AI module contracts.