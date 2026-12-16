# Plan / POA Weekly Patterns

Reusable patterns from the S3 Plan POA slice that apply whenever a feature has weekly planning with carry-over, inline editing, and legacy TSV export.

## 1. Single week normalization helper

**Rule:** The week is always normalized to its Monday in **exactly one shared helper**, not repeated in handlers, jobs, or the export builder.

```rust
// src/actions/plan.rs
pub fn week_start(date: Date) -> Date {
    let days_from_monday = date.weekday().num_days_from_monday();
    date - Duration::days(days_from_monday as i64)
}
```

Every public function that takes a `week` parameter calls `week_start(week)` at the entry point. This includes `create_item`, `update_item`, `carry_over`, `unplanned_done`, `weekly_plan_tsv`, and any query scope.

## 2. Carry-over idempotency

**Rule:** `carry_over(target_week, employee_id)` clones rows from the previous week whose status is still open (`not_started`, `in_progress`, `blocked`) into `target_week`. It must be safe to call twice with no duplicates.

Deduplication key: since plan rows reference external tasks via `external_refs` (not a column), the dedup key is `(product_code, title)` per `week + employee_id`. If a row with the same product and title already exists in the target week, skip it.

Carried rows:
- `carry_over = true`
- `first_planned` copied from the source row's `first_planned` (or its week if null) — history is preserved
- `exec_date` and `done_date` cleared (the user must re-plan)
- `status` reset to `not_started`

## 3. Unplanned-done query

Returns tasks from the mirror table (`tasks_cache`) that were finished this week (`dev_done_at` in the week range) and belong to the employee, **excluding** tasks already referenced by a plan row this week (lookup via `external_refs` where `entity_type = 'plan_item'`).

Returns a read-only struct: `{ external_id, title, product_code, done_date }` — no writes.

## 4. TSV export with legacy labels

**Rule:** The DB stores codes (`high/medium/low`, `not_started/in_progress/blocked/done/declined`), the export emits legacy labels (`High/Medium/Low`, `Not Started/In Progress/Blocked/Done/Declined`).

- Read the legacy source for the literal labels: `rg -n 'Execution Date|Priority|High|Medium|Low|Not Started' ../ref-app/src`
- One code→label map in the builder (`priority_label`, `status_label`)
- Columns per §4.6: `Project, Task, Execution Date, Priority, Is AdHoc, Carry Over, First Planned, Blocker / Issue, Status, Done Date, PIC`
- `Y`/`N` for boolean flags
- `Done Date` blank when outside the week
- Tabs and newlines stripped from every cell
- Unplanned rows appended with `Not planned` + `Done`
- Filename: `weekly-plan_<Monday>.tsv`

## 5. Authorization pattern

- Anggota: sees/edits only their own rows (404 for others, even if they pass another `employee_id` on create)
- Lead: sees all via `plans.manage` permission, can filter by employee
- `PlanItemPolicy::manage` returns `Access::deny_as_not_found()` for cross-employee access (404 not 403)

## 6. Tests

- Direct action tests (`tests/plans.rs`): week normalization (Wed/Sun → same Monday), carry-over idempotency, unplanned-done excludes already-planned, TSV header/order/Y-N/blank/Done-Date/tab-cleaning/Not-planned rows
- HTTP tests (`tests/plans_http.rs`): guest, scope, create/update/delete, carry-over endpoint, export headers

## 7. Frontend

- Week picker persisted in URL query (`?week=YYYY-MM-DD`, server-normalized Monday)
- Lead: employee selector (`?employee=`)
- Editable table with inline save/cancel/delete per row
- Add-row form, carry-over button, read-only unplanned-done block, export link
- Server-side state, Inertia forms like sibling pages

## 8. Support capture (S5) — one transaction: capture + task + worklog + plan item

**Rule:** A support capture is one user action that produces a TaskMgr task, a worklog entry, and a plan item (origin=support, is_adhoc=true) — all linked via `external_refs`. No local task ids; TaskMgr remains system of record.

- **Table** `support_captures`: `employee_id`, `product_code`, `module_code`, `problem`, `source`, `hours`, `work_date`, `reported_by`, `correlation_id` (unique), `plan_item_id`, `status` (`draft/queued/published/failed`), `last_error`, `published_at`
- **Action `capture(user, input)`** (in `src/actions/support.rs`): one DB transaction —
  1. Create `support_captures` row (status `queued`, `correlation_id` generated)
  2. Create `plan_items` row via `plan::create_item` (origin=support, is_adhoc=true)
  3. Create `integration_outbox` row (`event_type=support.published`)
  4. Dispatch `PublishSupportJob`
  5. If caller supplies `existing_task_id`: skip task creation, link `external_refs` immediately, queue worklog via `worklog::queue_entry`, mark capture `published`
- **Job `PublishSupportJob`** (queue `sync`, backoff 30s/2m/10m):
  1. Call `TaskCreator` to create TaskMgr task
  2. Link `external_refs` for capture AND plan item to the new task `external_id`
  3. Queue worklog via `worklog::queue_entry` with the new `external_id`
  4. Mark capture `published`
- **Failure taxonomy** (same queue, no new dependency):
  - `Rejected` (4xx) → capture `failed`, `last_error` set, **no worklog queued**, note preserved
  - `Unreachable` (connection) → retry with backoff, capture stays `queued`
  - `Unknown` (timeout/5xx after request may have been accepted) → capture `failed`, `last_error`, **no auto-retry** — task may already exist in TaskMgr, human must reconcile
- **Idempotency**: `correlation_id` unique; duplicate capture returns existing row
- **Tests** (`tests/support.rs`): 7 scenarios — capture writes 1 capture + 1 plan + 1 outbox + dispatches job; job creates task + 2 refs + 1 worklog + marks published; Rejected keeps note+stops; Unreachable keeps queued+retries; Unknown marks failed no retry; existing_task_id skips creation; duplicate returns existing

## 9. "Tambah ke Plan" from task detail panel

**Rule:** Task detail panel has a button to create a plan item directly from the task, pre-filled with the task's product_code and title.

- **Endpoint** `POST /plans/from-task/{task_external_id}` — handler `store_from_task`
- **Duplicate check** via `external_refs` (entity_type=`plan_item`, system=`taskmgr`, external_id=`task_external_id`, week=target) → returns **409** with existing plan item
- **Input**: `week` (date, normalized to Monday), `exec_date` (optional), `priority` (enum high/medium/low), `employee_id` (optional, Lead only)
- **Plan item created**: `product_code`/`title` from task, `exec_date`/`priority`/`week` from form, `origin=planned`, `is_adhoc=false`
- **Link** `external_refs` with `meta.source=from_task`
- **Policy**: anggota only for own tasks (404); Lead can specify `employee_id` for another employee
- **UI**: button (+) next to Worklog in task drawer → modal (week default this Monday, **exec_date default empty**, priority default medium) → toast success / 409 toast with link
- **Helper text for exec_date**: "Opsional — isi kapan developer mau kerjakan (kosong = belum tentu)"
- **Tests**: owner create + refs linked, duplicate 409, anggota 404 other's task, Lead create for other, invalid priority/week rejected

## 10. Idempotency key patterns

| Domain | Key source | Uniqueness |
|---|---|---|
| Worklog | FNV-1a hash of `employee|task|date|hours|norm_desc` | `worklog_entries.idempotency_key` unique |
| Support | `correlation_id` (UUID v7) | `support_captures.correlation_id` unique |
| Task action | outbox `id` + `event_type` + `entity_id` | outbox unique per entity/event |

**FNV-1a choice** is arbitrary but consistent — any fast non-crypto hash works as long as the same normalization is applied on create and duplicate check. The hash must be computed identically in the handler and any background reconciliation.
