# AI Assistant Platform — Desain Arsitektur

> **Catatan:** Dokumentasi ini bersifat authoritative untuk pengembangan fitur AI mendatang. Selalu rujuk ke `integration-architecture.md` untuk batas sistem, dan `kpi-app-execution-plan.md` untuk aturan skema/slice.

---

## 1. Visi & Scope

**Tujuan:** Membangun AI Assistant terpusat untuk tim Developer yang mengurangi beban administratif, mempercepat alur kerja harian, dan mendokumentasikan keputusan proyek.

**Persona utama:**
- **Lead** — membuat catatan harian, memutuskan task follow-up, mereview worklog, mencatat keputusan
- **Developer** — mengisi worklog dari commit, menerima task dari AI, mencatat progress
- **Tim** — mencari konteks keputusan, riwayat task, knowledge base

**Fitur Inti (Roadmap):**
1. **Generate Tasks** (sudah ada: `/ai/tasks`) — natural language → structured tasks → TaskMgr
2. **Worklog from Commits** — git log/diff → draft worklog → review → submit
3. **Lead Notes → Tasks** — free-text notes harian → AI extract actionable tasks → preview → create
4. **Decision Log** — simpan keputusan proyek (konteks, keputusan, rationale) + semantic search
5. **Unified Assistant Chat** — chat interface dengan tool-calling ke semua skill di atas

---

## 2. Arsitektur High-Level

```
┌────────────────────────────────────────────────────────────────────────┐
│                         AI Assistant Core                               │
│  ┌─────────────┐  ┌─────────────┐  ┌─────────────┐  ┌─────────────┐   │
│  │  Skills     │  │  Context    │  │  Memory     │  │  Orchestrator│   │
│  │  (tools)    │  │  Providers  │  │  (Vector)   │  │  (Planner)   │   │
│  └─────────────┘  └─────────────┘  └─────────────┘  └─────────────┘   │
└────────────────────────────────────────────────────────────────────────┘
        │                │                │                │
        ▼                ▼                ▼                ▼
┌───────────────┐ ┌───────────────┐ ┌───────────────┐ ┌───────────────┐
│ Generate      │ │ Worklog       │ │ Lead Notes    │ │ Decision      │
│ Tasks         │ │ Assist        │ │ → Tasks       │ │ Log           │
│ (Skill 1)     │ │ (Skill 2)     │ │ (Skill 3)     │ │ (Skill 4)     │
└───────────────┘ └───────────────┘ └───────────────┘ └───────────────┘
        │                │                │                │
        └────────────────┴────────────────┴────────────────┘
                                     │
                    ┌────────────────┴────────────────┐
                    ▼                                 ▼
            ┌───────────────┐                 ┌───────────────┐
            │  TaskMgr      │                 │  Local DB     │
            │  (external)   │                 │  (mirror + KB)│
            └───────────────┘                 └───────────────┘
```

---

## 3. Domain Models (Local DB)

### 3.1 `ai_generations` (Sudah Ada — Perlu Update untuk Background Job)
```sql
-- Existing, tambah kolom untuk background job:
ALTER TABLE ai_generations ADD COLUMN status VARCHAR(32) NOT NULL DEFAULT 'generating';
-- status: generating | ready | failed
ALTER TABLE ai_generations ADD COLUMN proposals JSONB NOT NULL DEFAULT '[]';
ALTER TABLE ai_generations ADD COLUMN error TEXT;
```

### 3.2 `lead_notes` (Baru — Phase 1)
```sql
CREATE TABLE lead_notes (
    id BIGSERIAL PRIMARY KEY,
    lead_id BIGINT NOT NULL REFERENCES users(id),
    note_date DATE NOT NULL DEFAULT CURRENT_DATE,
    content TEXT NOT NULL,              -- free text catatan harian
    tags TEXT[] DEFAULT '{}',           -- #meeting, #decision, #blocker, etc
    status VARCHAR(16) NOT NULL DEFAULT 'draft', -- draft | processed | archived
    processed_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE INDEX idx_lead_notes_lead_date ON lead_notes(lead_id, note_date DESC);
```

### 3.3 `lead_note_tasks` (Baru — Phase 1)
```sql
CREATE TABLE lead_note_tasks (
    id BIGSERIAL PRIMARY KEY,
    note_id BIGINT NOT NULL REFERENCES lead_notes(id) ON DELETE CASCADE,
    extracted_task JSONB NOT NULL,      -- {title, description, type_code, severity_code, priority_code, product_code, module_code, assignee_user_id, estimated_hours}
    status VARCHAR(16) NOT NULL DEFAULT 'proposed', -- proposed | approved | rejected | created
    approved_at TIMESTAMPTZ,
    approved_by BIGINT REFERENCES users(id),
    ai_generation_id BIGINT REFERENCES ai_generations(id), -- link ke generation jika di-create via approve
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
```

### 3.4 `decisions` (Baru — Phase 2)
```sql
CREATE TABLE decisions (
    id BIGSERIAL PRIMARY KEY,
    title VARCHAR(255) NOT NULL,
    context TEXT NOT NULL,              -- background/masalah
    decision TEXT NOT NULL,             -- keputusan yang diambil
    rationale TEXT,                     -- alasan (opsional)
    tags TEXT[] DEFAULT '{}',           -- #architecture, #security, #process, #product
    related_task_external_ids TEXT[],   -- task IDs dari TaskMgr (via external_refs)
    related_note_ids BIGINT[],          -- link ke lead_notes
    author_id BIGINT NOT NULL REFERENCES users(id),
    decided_at DATE NOT NULL DEFAULT CURRENT_DATE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE INDEX idx_decisions_author_date ON decisions(author_id, decided_at DESC);
CREATE INDEX idx_decisions_tags ON decisions USING GIN(tags);
-- For semantic search (Phase 2b): add pgvector column + embedding
```

### 3.5 `worklog_sources` (Baru — Phase 1, untuk Worklog from Commits)
```sql
CREATE TABLE worklog_sources (
    id BIGSERIAL PRIMARY KEY,
    employee_id BIGINT NOT NULL REFERENCES users(id),
    source_type VARCHAR(32) NOT NULL,   -- 'git_commits' | 'manual' | 'cli_paste'
    source_ref VARCHAR(255),            -- commit SHA, branch, PR URL, etc
    raw_content TEXT NOT NULL,          -- raw commit messages / diff / pasted text
    work_date DATE NOT NULL,
    processed_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE INDEX idx_worklog_sources_emp_date ON worklog_sources(employee_id, work_date DESC);
```

### 3.6 `assistant_conversations` (Baru — Phase 3, Unified Chat)
```sql
CREATE TABLE assistant_conversations (
    id BIGSERIAL PRIMARY KEY,
    user_id BIGINT NOT NULL REFERENCES users(id),
    title VARCHAR(255),                 -- auto-generated dari first message
    status VARCHAR(16) NOT NULL DEFAULT 'active', -- active | archived
    context JSONB DEFAULT '{}',         -- {skills_used, repo_refs, task_refs, decision_refs}
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE assistant_messages (
    id BIGSERIAL PRIMARY KEY,
    conversation_id BIGINT NOT NULL REFERENCES assistant_conversations(id) ON DELETE CASCADE,
    role VARCHAR(16) NOT NULL,          -- 'user' | 'assistant' | 'tool'
    content TEXT NOT NULL,
    tool_calls JSONB,                   -- untuk role='assistant' dengan tool calls
    tool_call_id VARCHAR(64),           -- untuk role='tool'
    metadata JSONB DEFAULT '{}',        -- {tokens, latency_ms, skill_used}
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
```

---

## 4. Skills (Tools) — Interface Yang Dipakai Orchestrator

Setiap skill adalah unit mandiri yang bisa dipanggil oleh orchestrator (atau langsung via API).

### Skill 1: `generate_tasks` (Sudah Ada)
- **Input:** `{text, product_codes?, assignee_preferences?}`
- **Output:** `{proposals: ProposedTask[]}`
- **Implementation:** `src/actions/ai.rs::generate_tasks()` + background job

### Skill 2: `draft_worklog_from_commits` (Phase 1)
- **Input:** `{employee_id, work_date, commits: [{sha, message, diff?, files[]}]}`
- **Output:** `{draft: WorklogDraft}` — {hours, description, task_external_id?, confidence}
- **Rules:** Map commit ke task via `external_refs` (message contain task ID), group by task, estimate hours dari diff size/complexity

### Skill 3: `extract_tasks_from_notes` (Phase 1)
- **Input:** `{note_id, note_content, allowed_products, allowed_modules, allowed_assignees}`
- **Output:** `{tasks: ExtractedTask[]}` — mirip ProposedTask tapi dari note
- **Rules:** Hanya extract actionable items; skip informational; default severity MEDIUM, priority NORMAL

### Skill 4: `log_decision` (Phase 2)
- **Input:** `{title, context, decision, rationale?, tags?, related_task_ids?, related_note_ids?}`
- **Output:** `{decision_id}`
- **Side-effect:** Create `decisions` row + `external_refs` ke task/note

### Skill 5: `search_decisions` (Phase 2b)
- **Input:** `{query, tags?, author_id?, date_range?}`
- **Output:** `{decisions: Decision[]}` — ranked by relevance (pgvector + keyword)

### Skill 6: `chat_with_assistant` (Phase 3)
- **Input:** `{conversation_id?, messages[], available_skills[]}`
- **Output:** `{response, tool_calls?}` — streaming SSE

---

## 5. Background Job Pattern (Standard untuk Semua AI Skills)

> **Pola wajib** untuk menghindari timeout dan memastikan reliability.

```
┌─────────────────────────────────────────────────────────────────┐
│                    REQUEST FLOW (Sync)                           │
├─────────────────────────────────────────────────────────────────┤
│ POST /api/ai/{skill}                                             │
│   → Validate input                                               │
│   → Create {skill}_generation row (status=generating)           │
│   → Dispatch {Skill}Job (queue=sync, timeout=10min, retry=3)    │
│   → Return {generation_id}                                       │
└─────────────────────────────────────────────────────────────────┘
                              │
                              ▼
┌─────────────────────────────────────────────────────────────────┐
│                    JOB FLOW (Async)                              │
├─────────────────────────────────────────────────────────────────┤
│ {Skill}Job:                                                      │
│   → Load generation row                                          │
│   → Call LLM (with json_schema enforcement)                     │
│   → Parse & validate                                             │
│   → On success: save proposals, status=ready                    │
│   → On failure: status=failed, error=...                        │
│   → Retry via outbox pattern if external call needed            │
└─────────────────────────────────────────────────────────────────┘
                              │
                              ▼
┌─────────────────────────────────────────────────────────────────┐
│                    POLLING FLOW (Frontend)                       │
├─────────────────────────────────────────────────────────────────┤
│ GET /api/ai/generations/{id}                                     │
│   → Return {status, proposals?, error?}                         │
│   → Frontend poll setiap 2s hingga status != generating         │
└─────────────────────────────────────────────────────────────────┘
```

**Job Config Template:**
```rust
#[job(
    queue = "sync",
    tries = 3,
    backoff = [30.seconds(), 2.minutes(), 10.minutes()],
    timeout = 10.minutes()
)]
pub struct GenerateAiTasksJob { ... }
```

---

## 6. Integrasi Repository (Worklog from Commits)

### 6.1 Opsi yang Dievaluasi

| Opsi | Reliability | Effort | Privacy | Real-time | Rekomendasi |
|------|-------------|--------|---------|-----------|-------------|
| **CLI Tool (dev run lokal)** | High (dev control) | Low | Full local | Manual | **Phase 1: START HERE** |
| GitHub/GitLab API (app pull) | High (auto) | Medium | Need token | Scheduled | Phase 1b |
| Webhook (push→app) | Real-time | High | Need infra | Instant | Phase 2 |
| GitHub App / GitLab Integration | Best (fine-grained) | High | Org approval | Instant | Phase 3 |

### 6.2 CLI Tool Design (Phase 1a)

**Nama:** `kpi-worklog` (binary terpisah, ditulis di Rust/Go/Node — bebas)

**Flow:**
```bash
# Developer run di laptop
kpi-worklog generate --date today --repo . --api-url http://localhost:8000 --token $KPI_TOKEN

# Output:
# 1. Baca git log --since="yesterday 00:00" --until="today 23:59" --author="$(git config user.email)"
# 2. Filter commit yang relevan (skip merge, chore, style)
# 3. Kirim ke API: POST /api/ai/worklog/draft {commits[], work_date}
# 4. API return draft worklog entries
# 5. CLI tampilkan preview → dev konfirmasi (y/n/edit)
# 6. Submit: POST /api/worklogs {entries[]}
```

**API Endpoints Baru:**
- `POST /api/ai/worklog/draft` → Skill 2 (return draft, TIDAK simpan)
- `POST /api/worklogs` (existing) → Submit worklog entries

**Keuntungan CLI:**
- Zero infra baru
- Dev kontrol penuh data apa yang dikirim
- Bisa jalan di CI/CD nanti untuk auto-draft
- Tidak perlu token GitHub/GitLab di server aplikasi

---

## 7. Phase Breakdown & Estimasi

### Phase 0: Background Job untuk Generate Tasks (Sekarang — 1-2 hari)
- [ ] Migration: `status`, `proposals`, `error` ke `ai_generations`
- [ ] Job: `GenerateAiTasksJob` (queue=sync, timeout=10min)
- [ ] Handler: `POST /api/ai-tasks` → create generation + dispatch job → return id
- [ ] Frontend: Polling `GET /api/ai-generations/{id}` seperti approve flow
- [ ] Test: Long text (>5min generation) tidak timeout

### Phase 1a: Worklog from Commits — CLI Tool (1-2 minggu)
- [ ] Model `worklog_sources` + migration
- [ ] Skill `draft_worklog_from_commits` + background job
- [ ] API `POST /api/ai/worklog/draft`
- [ ] CLI tool `kpi-worklog` (Rust: `clap` + `reqwest` + `git2`)
- [ ] Frontend: Halaman review draft worklog (opsional, bisa skip kalau CLI handle preview)

### Phase 1b: Lead Notes → Tasks (1 minggu)
- [ ] Models `lead_notes`, `lead_note_tasks` + migrations
- [ ] Skill `extract_tasks_from_notes` + background job
- [ ] API CRUD notes + `POST /api/ai/notes/{id}/extract-tasks`
- [ ] Frontend: Halaman catatan Lead + tombol "Ekstrak Task"

### Phase 2a: Decision Log (1-2 minggu)
- [ ] Model `decisions` + migration
- [ ] Skill `log_decision`, `search_decisions` (keyword dulu)
- [ ] API CRUD decisions + search
- [ ] Frontend: Halaman daftar keputusan + search

### Phase 2b: Semantic Search (1 minggu)
- [ ] pgvector extension + embedding column di `decisions`
- [ ] Background job generate embedding saat create/update decision
- [ ] Skill `search_decisions` pakai vector similarity + keyword hybrid

### Phase 3: Unified Assistant Chat (Ongoing)
- [ ] Models `assistant_conversations`, `assistant_messages`
- [ ] Orchestrator dengan tool-calling (OpenAI function calling format)
- [ ] SSE streaming endpoint
- [ ] Frontend: Chat UI (mirip Hermes/Claude)

---

## 8. Aturan Desain yang Mengikat

1. **No local task numbers** — semua task rujukan ke TaskMgr via `external_refs`
2. **Writes may be attempted inline** — LLM calls stay behind background jobs + outbox; TaskMgr writes attempt inline and fall back to outbox + queue when unreachable
3. **Master data as codes** — product_code, module_code, type_code, severity_code, priority_code disimpan sebagai kode; resolve nama di render/export
4. **Structured output enforcement** — semua LLM call pakai `json_schema` (strict=true) via `ResponseFormat::JsonSchema`
5. **Idempotency** — setiap write external pakai idempotency key (hash input deterministik)
6. **Audit trail** — setiap AI-generated content yang di-approve user harus traceable ke generation row
7. **Queue isolation** — AI jobs pakai queue `sync` terpisah dari default; worker WAJIB `queue:work --queue=sync,default`

---

## 9. Environment Variables Baru

```env
# AI Provider (sudah ada di ai_configs per user, tapi default untuk CLI/system)
AI_DEFAULT_BASE_URL=http://localhost:20128/v1
AI_DEFAULT_MODEL=qwen2.5-coder:7b

# CLI Tool auth (untuk kpi-worklog)
KPI_CLI_API_TOKEN=           # long-lived token untuk CLI, scoped ke worklog draft only

# pgvector (Phase 2b)
PGVECTOR_ENABLED=false
```

---

## 10. Referensi & Dependencies

- `integration-architecture.md` — batas sistem, `external_refs`, outbox pattern
- `kpi-app-execution-plan.md` — skema data, aturan slice, naming conventions
- `kpi-app-overview.md` — fitur per fase, peta layar, keputusan terbuka
- `docs/progress.md` — status implementasi terkini

---

## 11. Catatan untuk Implementor

- **Mulai dari Phase 0** — unlock text panjang untuk semua skill AI mendatang
- **CLI tool terpisah** — jangan gabung ke binary utama; biarkan dev install via `cargo install` atau download binary
- **Skill = pure function + job** — logic di `src/actions/ai_*.rs`, job di `src/jobs/` atau inline `#[job]`
- **Frontend polling pattern** — sudah terbukti jalan di approve flow; reuse komponen `useGenerationPolling`
- **Test dengan fake LLM** — `tests/ai.rs` sudah punya pattern `AiHttpClient` fake; extend untuk skill baru

---

*Dokumen ini hidup — update saat arsitektur berubah. Otoritas tertinggi: `integration-architecture.md` untuk batas sistem, dokumen ini untuk arsitektur AI internal.*