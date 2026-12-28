#!/usr/bin/env node
// Architecture rules that ast-grep cannot express because they match text inside string literals
// and migration bodies rather than Rust syntax. `npm run lint:arch` runs `ast-grep scan` first,
// which covers the syntax rules (R1 integration-boundary, R6 test-role-defaults in
// tools/ast-grep/rules), then this script:
//
//   R2 migration-no-destructive        no DROP / TRUNCATE / DELETE FROM in database/migrations
//   R3 migration-no-external-id-columns no taskmgr_id / taskmgr_task_id / <system>_*_id columns;
//                                      point at rows through external_refs instead
//   R4 no-migrate-fresh                no `migrate:fresh` or `db:wipe` token in src or tests
//
// R5 (CRUD-only handler names) is deliberately absent: most legacy handler modules still expose
// non-CRUD verbs (manage, export, take, sync, pull_master, ...), so a rule today would need to
// grandfather more than half of src/http/handlers and would gate nothing.
//
// Every rule carries an explicit grandfather list of legacy files. Never append to one: move the
// violation out or the rule has no teeth.

import { readdirSync, readFileSync, statSync } from 'node:fs';
import { join, relative } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = join(fileURLToPath(new URL('.', import.meta.url)), '..');

const MIGRATIONS = 'database/migrations';
const SOURCE_TREES = ['src', 'tests'];

/** R2: legacy migrations that still run a destructive statement. */
const DESTRUCTIVE_GRANDFATHERED = new Set([
    // Moves tasks_cache.taskmgr_task_id into external_id, then drops the old column.
    '2026_12_11_130520_migrate_tasks_cache_system_external_id.rs',
    // Replaces supervisor_id / replacement_id with the printed-form name columns.
    '2026_12_24_110000_use_free_text_people_on_leave_requests_table.rs',
]);

/** R3: legacy migrations that predate external_refs. */
const EXTERNAL_ID_COLUMN_GRANDFATHERED = new Set([
    // users.taskmgr_username / taskmgr_user_id come from the original TaskMgr login.
    '2026_12_10_063009_add_taskmgr_identity_to_users_table.rs',
    // tasks_cache.taskmgr_task_id before external_refs existed.
    '2026_12_10_065935_create_tasks_cache_table.rs',
    // Only carries taskmgr_task_id in the data-move UPDATE above; adds no new such column.
    '2026_12_11_130520_migrate_tasks_cache_system_external_id.rs',
]);

// External systems whose ids belong in external_refs, never in a domain column.
const EXTERNAL_SYSTEMS = ['taskmgr', 'documenso', 'odoo'];

const DESTRUCTIVE = [
    // Schema builder
    /\bdrop_column\b/,
    /\bdrop_if_exists\b/,
    /\bdrop_table\b/,
    /\.drop\s*\(/,
    // Raw SQL
    /\bDROP\s+TABLE\b/i,
    /\bALTER\s+TABLE\b[^;]*\bDROP\b/i,
    /\bTRUNCATE\b/i,
    /\bDELETE\s+FROM\b/i,
];

const EXTERNAL_ID_COLUMN = new RegExp(`\\b(?:${EXTERNAL_SYSTEMS.join('|')})(?:_[a-z0-9]+)*_id\\b`, 'i');
const BANNED_COMMANDS = /\b(?:migrate:fresh|db:wipe)\b/;

const violations = [];

function walk(dir) {
    const entries = [];
    for (const name of readdirSync(join(root, dir))) {
        const path = join(dir, name);
        if (statSync(join(root, path)).isDirectory()) {
            entries.push(...walk(path));
        } else {
            entries.push(path);
        }
    }
    return entries;
}

function scan(path, patterns, { grandfather, id, why }) {
    const name = path.split('/').pop();
    if (grandfather?.has(name)) return;
    const source = readFileSync(join(root, path), 'utf8');
    const lines = source.split('\n');
    // Matched against the whole file so SQL split over several lines is still caught.
    const hits = new Set();
    for (const pattern of patterns) {
        for (const match of source.matchAll(new RegExp(pattern.source, `${pattern.flags}g`))) {
            hits.add(source.slice(0, match.index).split('\n').length);
        }
    }
    for (const line of [...hits].sort((a, b) => a - b)) {
        violations.push({ id, path, line, why, text: lines[line - 1].trim() });
    }
}

for (const path of walk(MIGRATIONS)) {
    if (!path.endsWith('.rs') && !path.endsWith('.sql')) continue;
    scan(path, DESTRUCTIVE, {
        id: 'migration-no-destructive',
        why: 'migrations are forward-only: add a column or table instead of dropping or deleting data',
        grandfather: DESTRUCTIVE_GRANDFATHERED,
    });
    scan(path, [EXTERNAL_ID_COLUMN], {
        id: 'migration-no-external-id-columns',
        why: 'link external rows through external_refs (system, external_id), not a <system>_id column',
        grandfather: EXTERNAL_ID_COLUMN_GRANDFATHERED,
    });
}

for (const tree of SOURCE_TREES) {
    for (const path of walk(tree)) {
        if (!path.endsWith('.rs')) continue;
        scan(path, [BANNED_COMMANDS], {
            id: 'no-migrate-fresh',
            why: 'migrate:fresh and db:wipe drop every table; never invoke them from application code',
        });
    }
}

if (violations.length > 0) {
    for (const v of violations) {
        console.error(`error[${v.id}] ${relative(root, join(root, v.path))}:${v.line}\n  ${v.why}\n  ${v.text}`);
    }
    console.error(`\n${violations.length} architecture violation(s)`);
    process.exit(1);
}

console.log('arch-lint: migrations and CLI tokens clean');
