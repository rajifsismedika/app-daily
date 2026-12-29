# Laravel for Rust Application

This is a full-stack Laravel for Rust application with an Inertia + Vue 3 + TypeScript + Tailwind frontend.

## Project Layout

- `src/app.rs` — Application configuration (`Application::configure()`), migrations, auth, routing, and middleware.
- `src/routes/` — Route definitions (`web.rs`, `api.rs`, `channels.rs`).
- `src/http/handlers/` — Request handlers organized by resource.
- `src/http/middleware/` — Application middleware (including `HandleInertiaRequests`).
- `src/actions/` — Domain actions: the business steps reused by handlers, jobs, and console commands.
- `src/integration/` — Clients for external systems, one folder per system (e.g. `taskmgr/`). Handlers never call these directly; the domain does, behind a small trait.
- `src/models/` — Database models and factories.
- `src/config/` — Application configuration structs.
- `src/console/` — Console commands.
- `src/events/` & `src/listeners/` — Application events and listeners.
- `database/migrations/` — SQL migrations.
- `resources/js/pages/` — Inertia Vue page components (single-file components).
- `resources/js/layouts/` — Shared Inertia layouts.
- `tests/` — Feature and direct component tests (`#[laravel::test]`).

## Product Docs

- `docs/design/kpi-app-overview.md` — overview aplikasi KPI Tim Developer (tujuan, fitur per fase, peta layar, keputusan terbuka). Baca ini sebelum menyentuh domain KPI.
- `docs/design/integration-architecture.md` — batas sistem dan kepemilikan data: posisi aplikasi terhadap TaskMgr, aturan integrasi yang mengikat, tabel pendukung (`external_refs`, `integration_outbox`, `api_clients`), dan urutan penerapannya. Baca ini sebelum menambah integrasi atau kolom baru.
- `docs/design/kpi-app-execution-plan.md` — rencana eksekusi Day-1: prasyarat, peta modul, skema data, aturan wajib, urutan slice + kriteria penerimaan, pembagian kerja.
- `docs/design/leave-plan.md` — rencana realisasi fitur Cuti + tanda tangan Documenso (F2): bahan legacy, skema, slice L0–L6, keputusan terbuka, serah-terima. Baca sebelum menyentuh cuti.
- `docs/design/estimation-plan.md` — estimasi jam per task (developer + Lead): alur, aturan visibilitas/kunci, urutan slice. Baca sebelum menyentuh estimasi atau plan.
- `docs/progress.md` — entrypoint status untuk melanjutkan tanpa riwayat chat: fase, slice, blocker, perintah verifikasi + hasil terakhir, catatan lingkungan & kuirk.

## Integration Boundaries

These are binding; `docs/design/integration-architecture.md` is the authority.

- TaskMgr remains the system of record for tasks, task status, and accounts. This app is the daily workspace plus the KPI data layer — never a second task manager. No task or task number exists only here.
- Pages read from the local mirror only. Writes to another system are attempted inline in the request; when the system is unreachable the outbox row stays pending and a queued job retries it, so a failed send never loses user input.
- Point at objects in other systems through `external_refs` (`link`/`ref_of`). Never add `<system>_id` columns to domain tables.
- Store master values (product, module, employee, type, status) as codes and resolve names from the mirror at render and export time. Free text is only for narrative fields.
- Keep third-party DTOs inside `src/integration/<system>/`; they must not reach handlers, pages, or the public API.
- Other applications integrate through `/api/v1` + webhooks only, never through this database.
- Copy direction is one way: external system → local mirror. KPI data is never overwritten by a read from TaskMgr.

## Commands

- Run tests: `cargo test` (filter by name, e.g. `cargo test posts`)
- Run app commands: `laravel <command>` (e.g. `laravel route:list`, `laravel list`, `laravel migrate`), or `cargo run -- <command>` if the `laravel` CLI is not installed
- Fast local loop: `npm run lint` (`cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, ast-grep and `tools/arch-lint.mjs`), then `cargo test` for the full suite
- Lint Rust: `npm run lint:rust`; architecture rules only: `npm run lint:arch`
- Format Rust: `cargo fmt`
- Typecheck frontend: `npm run types:check`
- Lint/format frontend: `npm run check` / `npm run check:fix`
- Build frontend assets: `npm run build` (or `npm run build:ssr` for SSR)

## Conventions

- Check the installed framework docs first. Never guess Laravel for Rust APIs from Laravel PHP or other Rust frameworks—use the `writing-laravel-rust-apps` skill to locate and read the exact Markdown docs for the installed `laravel-rust` version.
- Check sibling files before adding new code and match the application's existing patterns. Be disciplined about creating new folders—organize cleanly by domain, keep a model's factory and policy in the same file as the model, and group small sets of events or listeners together rather than splitting every type into its own file.
- Keep handlers lean and resource-oriented, using standard CRUD actions (`index`, `show`, `create`, `store`, `edit`, `update`, `destroy`). When an operation doesn't fit those verbs, create a focused sub-resource handler module rather than adding custom verb functions to an existing resource.
- Keep every external-system dependency inside `src/integration/<system>/` and reach it through a domain action. If a provider changes, only that folder should need edits.
- New handlers and migrations are gated by the rules in `tools/ast-grep/rules/` and `tools/arch-lint.mjs`; fix the code instead of extending their grandfather lists.
- Write expressive, direct, idiomatic Rust. Favor clear domain names, short cohesive functions, and shallow structure over layers of indirection (no speculative repositories or abstract wrappers). Use comments sparingly—only for a non-obvious *why*, never to narrate what the code does.
- Keep tests straightforward and focused on app behavior. Write HTTP feature tests (`app.get`, `app.post`, etc.) with subsystem fakes (`queue::fake`, `mail::fake`, etc.), and test jobs, listeners, and scheduled logic directly in their own test files. Verify changes with real tests rather than throwaway scripts, and do not test framework behavior itself.

## Skills

Load the relevant skill under `.agents/skills/` when working on these areas:

- `writing-laravel-rust-apps` — Locating version-matched framework docs, application structure, resource handlers, action functions, and Rust style.
- `database-and-models` — Models, typed queries, relationships, forward-only migrations, schema builder, and factories.
- `validation-and-input` — Typed request bodies (`Valid<T>`), query structs (`Query<T>`), authorization hooks, and custom rules.
- `auth-and-authorization` — Session/request authentication, auth pages, `#[policy]` structs, and permission checks.
- `queues-and-workflows` — Queued jobs, durable workflows, events, listeners, and scheduled tasks.
- `testing-laravel-rust-apps` — Writing feature tests, database/factory/seeder setup, faking subsystems, and testing jobs and scheduled code directly.
- `inertia-frontend` — Inertia v3 page, form, shared-prop, and Vite Plus conventions. Its examples are written in React while this app uses Vue 3 single-file components; adapt the pattern to Vue and confirm framework APIs against the version-matched docs instead of copying example code.
- `upgrading-laravel-rust` — Upgrading `laravel-rust` to the latest release and applying applicable changes from the bundled `docs/upgrade.md`.
- `kpi-app-conventions` — Project-specific conventions of this app: TaskMgr integration quick reference (endpoints, mirror rules, outbox), task-list UI (chip+popover filter bar, parent/child tree rendering), Plan POA and "Tambah ke Plan", AI modules, Inertia v3 + Vue 3 stack specifics, and project-only pitfalls. Load it for any slice touching TaskMgr mirrors, `/tasks` pages, plans, worklogs, or Vue pages.
