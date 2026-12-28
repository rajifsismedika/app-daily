# Plan: Tab "Cuti" (leave) in app-daily

Builds on `docs/design/leave-plan.md` (slices L0-L6, Documenso signing). This plan refines L1/L5 UI + data flow
for the 3 requirements. Nothing is coded yet.

## Requirements -> design

| Req | Design |
| --- | --- |
| Profile reusable | `employee_profiles`, 1:1 with `users`. First visit to `/leave/new` with no profile -> profile card shown expanded + required. After save -> collapsed summary card ("Edit"), prefilled on every later request. Profile is snapshotted into `leave_requests.profile_snapshot` at submit, so old PDFs never change. |
| Leave form: manual fields | Manual: leave type, start date, end date, return date, replacement (select active employee), purpose/notes, destination address, phone during leave. Auto: applicant, `total_days` (computed from dates, read-only), `return_date` (suggested next workday, editable), **supervisor name + email (read-only)**. |
| Supervisor auto | Resolve in `actions::leave::resolve_supervisor(employee)`: `team_members.lead_id` for the employee -> else `employee_profiles.default_supervisor_id` -> else block submit with "Atasan belum diatur, hubungi Lead". Name/email resolved at render from `users`, never typed by user. |
| Form PTK manual | `leave_handover_tasks` rows: dynamic list (add/remove row) of `description` + `due_date`. Min 1 row to submit (confirm), max ~10. Free text only, not TaskMgr tasks. |

## UI (match current app, NOT the screenshot)

- Nav: add `{ label: 'Cuti', href: '/leave' }` to main items in `resources/js/layouts/AppLayout.vue` (after Catatan).
- Reuse `components/ui/*` (BaseInput, BaseSelect, BaseButton, BaseTable) and zinc/dark-mode classes from `Notes/Index.vue`.
- Pages `resources/js/pages/Leave/`:
  - `Index.vue` - list (mine; Lead: toggle `ScopeToggle` all), status badge, "Ajukan Cuti" button.
  - `Form.vue` (create/edit draft) - 3 stacked cards: Profil (collapsible), Pengajuan Cuti, Form PTK. Buttons: "Simpan Draf", "Pratinjau PDF", "Kirim".
  - `Show.vue` - read-only detail, status timeline, PDF download, Documenso link, cancel.
- Profile edit is inline in `Form.vue` via `PUT /leave/profile` (no separate page).

## Backend (Laravel for Rust)

- Migrations: `employee_profiles`, `leave_requests`, `leave_handover_tasks` (schema: leave-plan.md §4).
- `src/models/{employee_profile,leave_request}.rs`, `src/actions/leave.rs`,
  `src/http/handlers/{leave,leave_profile}.rs`, routes in `src/routes/web.rs`.
- Permissions `leave.request` (all staff), `leave.manage` (Lead) in `src/actions/roles.rs`; run `roles:sync`.
- Validation (`Valid<T>`): end >= start, return > end, replacement != applicant, replacement + supervisor active, profile complete.
- Later slices (unchanged from leave-plan): PDF render (L2), Documenso send + outbox (L3), webhook (L4), deploy (L6).

## Slices

1. **C1 Profile + draft CRUD + nav + list (UI skeleton)** - migrations, models, policy, permissions, `Leave/{Index,Form}.vue`, tests. = leave-plan L1 + part of L5.
2. **C2 PDF preview** = L2 (after PDF option spike L0).
3. **C3 Documenso send** = L3.
4. **C4 Webhook + signed PDF** = L4.
5. **C5 Show/cancel/retry polish + deploy** = rest of L5, L6.

Start with C1; C2+ need open decisions below.

## Open decisions (need answer before C2/C3)

1. Digital signers: applicant -> replacement only (legacy), or + supervisor?
2. Leave type "Lainnya": free-text field needed?
3. Multiple leads per employee in `team_members`: pick `default_supervisor_id`, else first by id - OK?
4. Is `Form Cuti.xlsx` template final? Where do I get it (not in git)?
5. Leave balance tracking: assume none in v1.

## Verify (C1)

`cargo test leave`, `cargo clippy --all-targets`, `npm run types:check`, `npm run check`; manual browser check as Anggota and Lead.

## C3 plan: send to Documenso + email each signer (awaiting approval)

Decisions: signers = Pemohon -> Pengganti -> Atasan (SEQUENTIAL). Documenso sends the emails itself (`meta.distributionMethod: "EMAIL"`); in sequential mode it mails each signer when their turn comes. The app also shows each person's `signingUrl` only to its owner (Pemohon sees own link; others get it by email).

1. Migration: `leave_requests` add `signing_status` detail not needed; reuse `status` (`confirmed` -> `sending` -> `pending_signature`), plus `leave_signers` table (leave_request_id, role pemohon/pengganti/atasan, name, email, signing_order, documenso_recipient_id, signing_url, signed_at). Envelope id via `external_refs` (system=documenso).
2. `src/integration/signing/` (trait `SigningProvider` + `documenso.rs`): create envelope (PDF + recipients + 4 signature fields from the position table), distribute.
3. `actions::leave::send_for_signature`: outbox row `leave.submitted`, inline attempt, on failure stays pending and `SubmitLeaveJob` retries; no duplicate envelope (`externalId = leave-<id>` + external_refs check).
4. UI: "Kirim untuk Tanda Tangan" button on a confirmed request; Show page lists signers + status; own link button.
5. Tests with a fake provider (success, Documenso down -> pending, retry without duplicate).

Before building: send ONE real test email to the user's own address to confirm the Documenso instance has working SMTP. Webhook/status sync = C4.
