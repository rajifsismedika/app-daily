# Mirroring an external system of record

When this app keeps a local read-only mirror of another system (tasks, products, employees), two failure modes dominate: a client written against guessed API shapes, and a sync that can never bootstrap. Work through the sections in order.

## 1. Probe the live contract before writing the client

- Client code already in the repo is not evidence the contract is right; it may have been written from Laravel PHP habits and never actually executed. A checked-in OpenAPI file is closer but still drifts on casing, param names, and wrapper objects.
- Get one working credential and dump one real response per endpoint you need. Derive the DTO from that JSON, not from the local struct.
- Find the credential by reading the env of the tool that already talks to the system (sibling viewer/proxy repo). Reuse its auth mechanism: if it posts to `/api/v1/auth/login` with a service account and uses the returned JWT, do that — do not introduce a static bearer token the environment never had (`TASKMGR_API_TOKEN` style keys that are absent from `.env` mean the whole path has never run).
- Write the secret into the gitignored `.env`, never into a tracked file, and never echo it into the transcript. Log in a throwaway shell to verify:

```sh
set -a && . ../other-tool/.env && set +a
curl -s -o /tmp/login.json -w 'status=%{http_code}\n' -X POST "$BASE/api/v1/auth/login" \
  -H 'Content-Type: application/json' \
  -d "{\"username\":\"$USER\",\"password\":\"$PASS\"}"
python3 -c "import json;d=json.load(open('/tmp/login.json'));print(sorted(d), len(d.get('accessToken','')))"
```

- Config `Section` fields for optional credentials must be `Option<String>` with `#[env(..)]` so their absence does not break resolution at boot.
- Cache the short-lived token under a key with a TTL well below the token's own expiry; cache hits skip the login round-trip.

## 2. DTO rules that prevent silent breakage

- Every field you do not strictly need is `Option<T>` plus `#[serde(default)]`: real APIs omit keys instead of sending nulls, and a missing key fails a plain `Option` field.
- Id casing: `taskID` vs `taskId` — rename explicitly, do not rely on `rename_all = "camelCase"`.
- Wrapper shape is per-endpoint: the unfiltered collection may return a bare array while the filtered one returns `{items,total,page,pageSize}`. Verify each one separately.
- Query params drift too: `product=` not `productCode=`, `pageSize=` not `limit=`, page numbers 1-based.
- When the master record has no equivalent column locally (e.g. no `category`, only `description`), leave the local column NULL. Never stuff a similar field into it to avoid a null.

## 3. Test without the network

- Fixture a trimmed real sample as a JSON string and assert the DTO parses it, with unknown keys still present in the payload.
- Assert upsert idempotency: run the upsert twice with the same fixture, expect one row, with the second call updating values rather than inserting.
- Keep all such fixtures inside the integration module's tests; no live call in the suite.

## 4. Bootstrap ordering

- A per-entity sync button cannot fill an empty master table; the first row has to come from a "pull the list" path (route + policy + a recorded sync run). Build that before the per-entity sync, otherwise the page is empty on a fresh DB and looks broken.
- Record the list pull in the same run table: make the entity column nullable and add a `scope` column (`catalog` | `entity`) instead of a sentinel key.
- Preserve stale mirror rows when a toggle is switched off; stopping updates is not deleting data.
- After the first pull, confirm the queued per-entity syncs actually drain (queue table grouped by queue name). A worker subscribed to the wrong queue leaves the list pull green while every per-entity run stays `running`, which reads as a sync bug rather than a worker flag.

## 5. One owner per client

- Third-party DTOs and HTTP live in exactly one module (`src/integration/<system>/`); domain actions wrap it and handlers never touch it directly.
- After parallel work on the same repo, grep for a second definition of the same struct name and for the old query-string builders before accepting the work:

```sh
rg -n 'struct (TaskMgrProduct|TaskMgrTask)' src/
rg -n 'productCode=|limit=' src/
```

## 6. This project's system of record (TaskMgr)

Verified live; re-probe if the upstream app changes.

- Auth: `POST /api/v1/auth/login` `{username,password}` → `{accessToken, expiresAt (~24h), user{id,username,role}, permissions}`. Bearer JWT thereafter. A service account's credentials live in the TaskMgr viewer repo's `.env` (`TM_SERVICE_USER` / `TM_SERVICE_PASSWORD`).
- Products: `GET /api/v1/master/products` → JSON **array**; identity field is `code` (not `productCode`); also `name`, `description`, `active`, `defaultModuleCode`.
- Tasks: `GET /api/v1/tasks?product=<code>&page=1&pageSize=100` → `{items,total,page,pageSize}`; id field is `taskID`; optional timestamps (`devDoneAt`, `qaDoneAt`, `qcDoneAt`, `preAssignedUserID`) are absent when unset; `isDeleted` / `isOnHold` need mapping to status (`DELETED` / `HOLD`).
- Worklog has no API (form POST with session cookie + CSRF), so any worklog write is out of scope for a token-based client.

## 7. Filter UI convention (this project)

Cross-product task list (`/tasks`) uses chip + popover filter bar (`components/tasks/TaskFilterBar.vue`):

- **Produk**: search by code/name, checkbox list, `Pilih semua`/`Kosongkan`, selected badge count.
- **Status**: coloured badges as checkboxes, `DELETED` unchecked by default, `__all__` shortcut.
- **Assignee**: employee names from `/api/employees` (directory in `users` table) with `taskmgr_user_id` sub-label; raw IDs from cache not in directory shown at bottom with "(tidak di direktori)" badge; `Belum ditugaskan` = `__unassigned__` token.
- **Tanggal**: `dari`/`sampai` date inputs + `Terapkan`/`Hapus`, validation `dari <= sampai`.
- **Sort**: `reported` (newest first) or `status` (workflow order).
- **Ringkasan aktif + Reset** below chips.
- **Server-side only**: every change → `router.get(baseUrl, params, {preserveState, preserveScroll, replace})`; URL is shareable/bookmarkable.
- **Multi-value = comma-separated** (`?product=A,B&status=X,Y`). Repeated params lose all but last.
- **Per-product page** (`/products/{code}/tasks`) reuses the same component with `mode="local"` + `locked-product`.

This pattern is preferred over dropdowns or plain selects; port capability parity, not pixels.

## 8. Flash message handling (Inertia + Vue)

The `HandleInertiaRequests` middleware **must** share all three flash keys so the layout can render them:

```rust
Ok(props! {
    // ...
    success => request.session().ok().and_then(|s| s.get::<String>("success")),
    status  => request.session().ok().and_then(|s| s.get::<String>("status")),
    error   => request.session().ok().and_then(|s| s.get::<String>("error")),
})
```

Layout (`AppLayout.vue`) renders each in its own banner with distinct colours:
- `success` → emerald (green)
- `status` → blue
- `error` → red

Without this, POST handlers that return `Redirect::back().with("success", msg)` appear to do nothing — the redirect works but the user sees no confirmation. This is the most common "feature looks broken but code is correct" false alarm in this stack.

## 9. Employee directory sync (TaskMgr master users)

Master users live at `GET /api/v1/master/users` → array of `{id, displayName, username, role, active}`.

Sync action `pull_master_users(taskmgr: &TaskMgr)`:
- Upserts into local `users` by `taskmgr_user_id = TaskMgr.id`
- Sets `taskmgr_username = TaskMgr.username`, `name = displayName` (fallback `username`) **only on create** — manual edits in `/employees` are never overwritten
- Email = `{username}@taskmgr.local` (default, not changed if already set)
- Skips inactive users (`active: false`)
- Returns `(created, updated)` for flash message

Endpoint `GET /api/employees` returns the directory for filter assignee: only users with `taskmgr_user_id` set and `left_at IS NULL`. Used by `TaskFilterBar.vue` assignee popover. Raw IDs from cache not in directory are shown at the bottom with a badge — no data loss.

## 10. TaskMgr master users endpoint

- `GET /api/v1/master/users` → JSON **array** of `{id, displayName, username, role, active}` (70 active in prod)
- No wrapper, no pagination
- Used for directory sync only; does not need to be called during task sync
- Same service-account JWT as products/tasks endpoints

This endpoint enables the assignee filter to show names instead of raw UUIDs.

## 8. Delegate implementation with `laravel-rust-eng` profile

When a slice is clearly scoped and the brief can be self-contained, delegate to a worker with `profile: laravel-rust-eng`. The brief must include:
- Outcome as observable behaviour
- Workspace path and edit scope
- Context: distilled facts, decisions, exact error lines if any
- Pointers: files, symbols, doc sections
- Scope in/out
- Constraints (no commit, no migrate:fresh, no new deps, no shared DB, no credentials unless approved)
- Acceptance: behaviour-level must-haves + test cases (guest, unauthorized, invalid input, happy path)
- Verification: exact commands from repo root
- Output contract: ≤25 lines (status, files changed, commands with pass/fail, acceptance → evidence, open risks)

After the worker finishes, run the cheapest independent check yourself: `git status --short`, `git diff --stat`, and the exact test command with bounded output (`cargo test -q --test <file> 2>&1 | tail -30`; a bare name filter matches test names, not files, and can pass with zero of your tests run). Request an independent review only when risk justifies it (auth/policy, migrations/data integrity, public API, complex bug fix). If something fails, send one focused revision brief naming the failed criterion and its evidence. Use `continue` on the same worker when its context is still useful, otherwise start a fresh worker.

Retry policy: classify failure as ENV / CRASH/TIMEOUT / PROTOCOL / REAL_FAIL / DECISION. At most 2 similar retries. If evidence isn't improving, stop and report the blocker: exact command, key error, smallest decision needed.

This avoids the orchestrator becoming the bottleneck and keeps token use disciplined.

## 11. Worklog writes through the web session (TaskMgr)

TaskMgr has no worklog API; the only write path is the web form. Verified by reading the sibling viewer's server code, then treat as a contract to smoke-test once live.

- The API login (`POST /api/v1/auth/login`) returns a JWT and sets **no cookie**. The web session comes from a second, separate form login: `POST {base}/auth/login` with urlencoded `username` + `password` (no CSRF needed) → `Set-Cookie: taskmgn_session` and `taskmgn_csrf`, roughly 24h.
- CSRF is double-submit: echo the `taskmgn_csrf` cookie value as `X-CSRF-Token` on the form POST. No page scrape, no token endpoint.
- The form POST is `/tasks/:id/worklogs` with `taskId`, `description`, `date`, `hours`, form-urlencoded; it answers HTML, no id, no duplicate signal.
- **A queued job cannot read the server session**, so persist cookie + CSRF per user in the cache under a key like `taskmgr:web_session:{user_id}`, encrypted, TTL at or below the cookie's own lifetime. That is the only store both the handler and the job can reach.
- Sending needs a client with redirects disabled (`Policy::none()` on the re-exported reqwest) or a check on the final URL; otherwise a redirect to the login page looks like success.
- End states: 2xx/3xx back to the task page → sent; redirect to `/login` or 401 → keep the row `queued`, no retry, ask the user to log in again; timeout/5xx/unparseable HTML after the body was sent → `needs_check`, never auto-retried. `already_exists` can only be a human resolution, because the form returns no id to compare.
- Do not store the cookie in the outbox `payload`: it is plaintext jsonb and it also lands in the jobs table. Resolve it at send time by user id.
- **Flush queued worklogs on successful login** — after the web session is stored, dispatch the user's queued entries (bounded, e.g. ≤20 oldest first) from the login handler. The dispatch must never block or fail the login; log failures and continue. This implements the "queue never expires, flush after login" rule from the execution plan.
- Idempotency key = FNV-1a hash of `employee|task|date|hours|norm_desc`, unique on the local entry row. The FNV-1a choice is arbitrary but consistent; any fast non-crypto hash works as long as the same normalization is applied on create and on duplicate check.

### TaskMgr create-task endpoint (POST /api/v1/tasks)

Confirmed via `task-manager-openapi.yaml` (`RoutineTaskCreateRequest`). Required fields are `title`, `productCode`, `moduleCode` and `priorityCode` — module and priority are NOT optional, so mirror TaskMgr's `modules` master (`GET /api/v1/master/modules`) before building any general task creator. The support flow sends these:

| Field (snake_case) | API (camelCase) | Required | Value for support |
|---|---|---|---|
| `title` | `title` | yes | `Support: <problem summary>` |
| `description` | `description` | yes | problem detail from user |
| `product_code` | `productCode` | yes | user's product selection |
| `module_code` | `moduleCode` | **yes** | user's module code from the modules mirror |
| `type_code` | `typeCode` | no | `IMPROVEMENT` (fixed) |
| `priority_code` | `priorityCode` | **yes** | `NORMAL` (fixed) |
| `is_support` | `isSupport` | no | `true` |
| `is_ad_hoc` | `isAdHoc` | no | `true` |
| `ad_hoc_raised_by` | `adHocRaisedBy` | no | source: `chat_group`/`pm`/`qa`/`client` |
| `ad_hoc_reason` | `adHocReason` | no | problem text |
| `pre_assigned_user_id` | `preAssignedUserID` | no | taskmgr_user_id of assignee |
| `reported_at` | `reportedAt` | no | RFC3339 of work_date |

Response: `{taskID, title, status, productCode, moduleCode, typeCode, severityCode, preAssignedUserID, takenByUserID, devDoneAt, qcDoneAt, parentTaskID, isSubTask, isOnHold, isDeleted}`. No wrapper object.

**Outcome enum** (`CreateOutcome` in `src/integration/taskmgr/create.rs`):
- `Created(Box<TaskMgrTask>)` — parse response, extract `taskID` as `external_id`
- `Rejected(String)` — 4xx, payload refused, stop retrying
- `Unreachable(String)` — connection error, retry with backoff
- `Unknown(String)` — timeout/5xx after request may have been accepted; task may already exist, **do not auto-retry**, mark `needs_check` for human reconciliation

All DTOs stay inside `src/integration/taskmgr/` behind `TaskCreator` trait; tests fake the trait.

### Export label mapping (legacy compatibility)

When an export file must match a legacy app byte-for-byte:
1. **Read the legacy source** for the literal labels: `rg -n 'Execution Date|Priority|High|Medium|Low|Not Started' ../ref-app/src` before writing the builder.
2. **Store codes in the DB** (rule 13: master values as codes), emit legacy labels through **one code→label map in the builder** (e.g. `priority_label("high") → "High"`, `status_label("in_progress") → "In Progress"`).
3. A stored code leaking into the export file is not a product question to escalate — the legacy source already answers it, and escalating it stalls the slice on a turn the user should not have to spend.

### S5 Support capture (single-transaction: capture + task + worklog + plan item)

- `support_captures` table: `employee_id`, `product_code`, `module_code` (nullable), `problem`, `source` (chat_group/pm/qa/client), `hours` (numeric 4,2), `work_date`, `reported_by`, `correlation_id` (unique), `plan_item_id` (nullable), `status` (`draft/queued/published/failed`), `last_error`, `published_at`.
- `capture()` action: one DB transaction — `support_captures` (queued) + `plan_items` (origin=support, is_adhoc=true) + `integration_outbox` (event_type=support.published) → dispatches `PublishSupportJob`.
- If `existing_task_id` provided: skip task creation, link `external_refs` immediately, queue worklog, mark capture `published`.
- `PublishSupportJob` (queue `sync`, backoff 30s/2m/10m): calls `TaskCreator`, links `external_refs` for capture + plan item, queues worklog via `worklog::queue_entry` with new `external_id`, marks capture `published`.
- Failure taxonomy: `Rejected` (4xx) → capture `failed`, `last_error`, **no worklog**; `Unreachable` (connection) → retry; `Unknown` (timeout/5xx after request may have been accepted) → capture `failed`, `last_error`, **no auto-retry** — task may exist, human must reconcile.
- Idempotency: duplicate `correlation_id` (employee+product+problem+work_date) returns existing row.

### 12. Resolving foreign IDs to display names at render time

When the local mirror only stores foreign system IDs (e.g. TaskMgr `taskmgr_user_id`), but the UI must show human-readable names, resolve them in the handler via a single batch query:

```rust
// Collect unique foreign IDs from all items in the page
let mut foreign_ids = std::collections::HashSet::new();
for item in &items {
    if let Some(id) = &item.foreign_id {
        foreign_ids.insert(id.clone());
    }
}

// Single batch query to local users table
let mut name_map = std::collections::HashMap::new();
if !foreign_ids.is_empty() {
    let users = User::query()
        .filter(User::foreign_id_column.is_in(foreign_ids.into_iter().collect::<Vec<_>>()))
        .get()
        .await?;
    for user in users {
        if let Some(id) = user.foreign_id_column {
            name_map.insert(id, user.name);
        }
    }
}

// Enrich each item with the resolved name
let enriched: Vec<_> = items.into_iter().map(|item| {
    let resolved_name = item.foreign_id.as_ref().and_then(|id| name_map.get(id).cloned());
    json!({
        // ... other fields
        "display_name": resolved_name.unwrap_or_else(|| "Unassigned".to_string()),
        "original_foreign_id": item.foreign_id,
    })
}).collect();
```

**Why this pattern:**
- **Single query** per page load, not N+1 — scales to any page size
- **Cache-friendly** — the name map can be cached if the foreign system changes slowly
- **Graceful degradation** — missing mappings show a sensible default (`"Unassigned"`) instead of raw IDs
- **Frontend simplicity** — the page receives `display_name` directly, no client-side lookup needed
- **Filtering still works on IDs** — the original foreign IDs are preserved for filter logic

Applied in this project: `resolve_assignee_names()` in `tasks.rs` and `products.rs` for TaskMgr `taken_by_user_id` / `pre_assigned_user_id` → employee names from local `users` table via `taskmgr_user_id`.

### Notes from S4 implementation

- The existing `session.put("taskmgr_token", ...)` in `session.rs:52` is **write-only** (never read). It was left untouched per brief; if trivially safe to drop, remove it and note in the slice summary.
- **Encrypted cache as the session store for jobs** — this is the general pattern for any per-user secret a queued job must read: encrypt with `crypt::encrypt_string`/`decrypt_string` (or the app's equivalent), store under a namespaced key `system:purpose:{user_id}` with a TTL below the secret's natural expiry, and load/forget from both handlers and jobs. The HTTP `Session` is request-scoped and cannot be reached from a worker.
- **`flush_after_login` pattern** — in the login handler, after storing the external system's session, call a bounded flush (≤20 oldest queued entries for that user). The flush must be fire-and-forget from the login's perspective: on dispatch failure, log and continue; the user must still be logged in. This covers the execution plan rule: "after TaskMgr login succeeds, queued entries are sent in order without re-entry."
- The queue `sync` worker **must** run with `--queue=sync,default` or jobs on the `sync` queue sit forever with `sync_runs` stuck at `running` (looks like a sync bug but is a worker flag).
