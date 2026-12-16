# AI Task Builder (ported from task-viewer)

Source app: `~/www/task-mgr-mgr/task-viewer`.
- UI + calls: `src/App.vue` (`openAi`, `generateAiTasks`, `approveAi`, modal title `AI Task Builder`), settings `src/AiSettingsPage.vue`.
- Server proxy: `server/routes/ext/ai.js` (`POST /api/ai-tasks`, `POST /api/ai-test`).
- Worklog AI (`src/pages/WorklogAiPage.vue`, `server/routes/ext/worklog-ai.js`) is a DIFFERENT feature (commits + tasks → worklog entries); keep it out unless asked.

## Feature contract

Paste long text (meeting notes/spec/chat, 20–60000 chars) → AI returns a JSON array of 1..15 task proposals → user edits/checks rows → Approve creates one TaskMgr task per checked row (per-row result; one failure does not cancel the others).

- Model call: `POST {baseUrl}/chat/completions`, `Authorization: Bearer {apiKey}`, body `{model, messages, temperature: 0.2}`, timeout ~120 s. Config: `baseUrl` (source default `http://127.0.0.1:20128/v1`), `apiKey`, `model`.
- Inputs to the prompt: source text, product list (`code`, `name`) — optionally narrowed to candidate products, and modules `{productCode, code, name}` filtered to those products.
- Proposal shape: `title` (≤200), `description` (≤4000), `priorityCode` ∈ URGENT|HIGH|NORMAL|LOW, `severityCode` ∈ LOW|MEDIUM|HIGH|CRITICAL (or ""), `typeCode` ∈ ANALYSIS|BUG|FEATURE|IMPROVEMENT|SUBTASK, `productCode` must be in the sent product list else ""; `moduleCode` must be a module of that product else "".
- Tolerant parse: strip ``` fences, take the outermost `[...]`, coerce invalid enums to defaults; reject non-array / empty result.
- Approve payload per row: `{title, description, productCode, moduleCode, typeCode, priorityCode}` plus `severityCode` when set. `isSupport`/`isAdHoc` are not sent (general task). Missing module is a validation error per row (TaskMgr requires moduleCode).
- Manual Gemini mode: build the same prompt client-side in a copyable textarea, user pastes the JSON reply back, import runs the same validation.
- Connectivity test: `GET {baseUrl}/models`; if unavailable, fall back to a 1-token chat call.

## Port decisions recorded for this app (user-approved)

- Scope: AI Task Builder only (Worklog AI is a separate later slice).
- Access: Lead-only (new permission in `AppRole::Lead` + policy mirroring `ProductPolicy::manage`).
- Config: DB per user, `api_key` encrypted; settings page `/ai/settings` (Lead-only) + test-connection action.
- Generation: synchronous handler call to `src/integration/ai/` (explicit user exception to "no external call during a request"); TaskMgr task creation still goes through outbox + queue `sync` job + `TaskCreator`, then upsert `tasks_cache` + link `external_refs`.
- Manual Gemini mode included in v1.
- Prerequisite slice: `modules` mirror (migration + `GET /api/v1/master/modules` in the product-master pull).
- Roadmap order: modules mirror → AI config + gateway + settings/test → generate + approve (drafts/outbox/job + general create payload) → `/ai-tasks` page + nav → tests. Orchestrator updates `docs/progress.md`; workers never edit docs.
- Target design doc previously said AI task builder was not brought (`docs/design/kpi-app-overview.md`); the user's new decision overrides that line — update progress when the feature lands.

Note: the target repo's working tree may already carry unrelated WIP (hierarchical task UI, console command files) — keep those paths out of briefs as off-limits.
