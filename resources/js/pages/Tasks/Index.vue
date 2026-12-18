<script setup lang="ts">
import { computed, ref } from 'vue';
import { router } from '@inertiajs/vue3';

import TaskFilterBar from '@/components/tasks/TaskFilterBar.vue';
import WorklogPanel from '@/components/worklogs/WorklogPanel.vue';
import AddToPlanModal from '@/components/tasks/AddToPlanModal.vue';
import type { WorklogEntryRow } from '@/components/worklogs/worklog';
import {
    queryFromEcho,
    stateFromEcho,
    statusBadgeClass,
    type TaskFilterOptions,
    type TaskFiltersEcho,
    type TaskFilterState,
} from '@/components/tasks/filters';

interface TaskRow {
    id: number;
    system: string;
    external_id: string;
    product_code: string;
    module_code: string | null;
    title: string;
    type_code: string | null;
    severity_code: string | null;
    status: string;
    pre_assigned_user_id: string | null;
    taken_by_user_id: string | null;
    assignee_name: string;
    taken_by_name: string | null;
    pre_assigned_name: string | null;
    dev_done_at: string | null;
    qc_done_at: string | null;
    synced_at: string | null;
    created_at: string;
    reported_at: string | null;
    updated_at: string;
    blocked: boolean;
    parent_external_id: string | null;
    is_subtask: boolean;
    children?: TaskRow[];
    _depth?: number;
}

interface QueuedAction {
    task_id: number;
    external_id: string;
    event_type: string;
    status: string;
    last_error: string | null;
}

const props = defineProps<{
    tasks: TaskRow[];
    filters: TaskFiltersEcho;
    options: TaskFilterOptions;
    task_actions: QueuedAction[];
    worklogs: WorklogEntryRow[];
    worklog_session: boolean;
}>();

interface TaskLink {
    label: string;
    url: string;
}

interface TaskAttachment {
    name: string;
    meta: string;
}

interface TimelineEntry {
    kind: string;
    at: string | null;
    iteration: number;
    by_name: string | null;
}

interface TaskDetail {
    description: string | null;
    notes: string | null;
    priority_code: string | null;
    complexity_code: string | null;
    iteration_count: number;
    discussion_count: number;
    release_status?: string | null;
    on_hold_reason?: string | null;
    tags: string[];
    links: TaskLink[];
    jam_links: TaskLink[];
    attachments: TaskAttachment[];
    timeline?: TimelineEntry[];
}

interface DiscussionMessage {
    id: string;
    author: string;
    text: string;
    created_at: string | null;
}

const selectedTask = ref<TaskRow | null>(null);
const detail = ref<TaskDetail | null>(null);
const discussion = ref<DiscussionMessage[]>([]);
const detailLoading = ref(false);
const detailError = ref<string | null>(null);
let detailRequest = 0;
const showWorklog = ref(false);
const showAddToPlan = ref(false);

// --- Client-side filtering with tree awareness (Excel-style like task-mgr-mgr) ---
// The server returns ALL tasks for selected products; we filter here so parents
// of matching children stay visible as containers.

// Parse echoed filters into reactive state
const filterProducts = ref<string[]>(props.filters.product || []);
const filterStatuses = ref<string[]>(props.filters.status || []);
const filterAssignees = ref<string[]>(props.filters.assignee || []);
const filterSearch = ref<string>(props.filters.q || '');
const filterReportedFrom = ref<string | null>(props.filters.reported_from || null);
const filterReportedTo = ref<string | null>(props.filters.reported_to || null);
const filterSort = ref<string>(props.filters.sort || 'reported');

// Sync filter state back to URL (debounced)
function updateFilters() {
    const params: Record<string, string> = {};
    if (filterProducts.value.length) params.product = filterProducts.value.join(',');
    if (filterStatuses.value.length) params.status = filterStatuses.value.join(',');
    if (filterAssignees.value.length) params.assignee = filterAssignees.value.join(',');
    if (filterSearch.value.trim()) params.q = filterSearch.value.trim();
    if (filterReportedFrom.value) params.reported_from = filterReportedFrom.value;
    if (filterReportedTo.value) params.reported_to = filterReportedTo.value;
    if (filterSort.value !== 'reported') params.sort = filterSort.value;

    router.get('/tasks', params, { preserveState: true, preserveScroll: true, replace: true });
}

// Debounced URL sync
let filterDebounce: ReturnType<typeof setTimeout> | null = null;
function scheduleFilterSync() {
    if (filterDebounce) clearTimeout(filterDebounce);
    filterDebounce = setTimeout(updateFilters, 150);
}

// Column matchers (Excel-style: own values only, empty = All)
function matchesProduct(task: TaskRow): boolean {
    return filterProducts.value.length === 0 || filterProducts.value.includes(task.product_code);
}
function matchesStatus(task: TaskRow): boolean {
    return filterStatuses.value.length === 0 || filterStatuses.value.includes(task.status);
}
function matchesAssignee(task: TaskRow): boolean {
    if (filterAssignees.value.length === 0) return true;
    const assignee = task.taken_by_user_id || task.pre_assigned_user_id;
    if (!assignee) return filterAssignees.value.includes('__unassigned__');
    return filterAssignees.value.includes(assignee);
}
function matchesSearchText(task: TaskRow): boolean {
    const q = filterSearch.value.trim().toLowerCase();
    if (!q) return true;
    const haystack = [
        task.external_id,
        task.title,
        task.assignee_name,
        task.taken_by_name || '',
        task.pre_assigned_name || '',
    ]
        .join(' ')
        .toLowerCase();
    return haystack.includes(q);
}
function matchesDateRange(task: TaskRow): boolean {
    const from = filterReportedFrom.value;
    const to = filterReportedTo.value;
    if (!from && !to) return true;
    const reportedAt = task.reported_at ?? task.created_at;
    if (!reportedAt) return false;
    const day = reportedAt.slice(0, 10);
    return (!from || day >= from) && (!to || day <= to);
}

// Row matches all active filters (AND across columns)
function matchesColumn(task: TaskRow): boolean {
    return (
        matchesProduct(task) &&
        matchesStatus(task) &&
        matchesAssignee(task) &&
        matchesSearchText(task) &&
        matchesDateRange(task)
    );
}

// Build task tree from flat list (parent/child hierarchy)
const taskMap = computed(() => {
    const map: Record<string, TaskRow> = {};
    props.tasks.forEach((task) => {
        map[task.external_id] = { ...task, children: [] };
    });
    return map;
});

// Excel-style tree filtering: a node renders if it matches columns OR has visible children
const taskTree = computed(() => {
    if (!props.tasks.length) return [];
    const map = taskMap.value;
    const roots: TaskRow[] = [];
    Object.values(map).forEach((task) => {
        if (task.parent_external_id && map[task.parent_external_id]) {
            map[task.parent_external_id].children!.push(task);
        } else {
            roots.push(task);
        }
    });

    // collectVisible: filter children first, then keep node if it matches OR has visible children
    const collectVisible = (node: TaskRow): boolean => {
        if (!node.children) return matchesColumn(node);
        node.children = node.children.filter(collectVisible);
        return matchesColumn(node) || node.children.length > 0;
    };

    const visibleRoots = roots.filter(collectVisible);
    // Sort roots by reported date descending (newest first)
    visibleRoots.sort(
        (a, b) => new Date(b.reported_at ?? b.created_at).getTime() - new Date(a.reported_at ?? a.created_at).getTime(),
    );
    return visibleRoots;
});

// Flatten tree with depth for rendering
const flatTaskTree = computed(() => {
    const result: TaskRow[] = [];
    const traverse = (node: TaskRow, depth: number) => {
        result.push({ ...node, _depth: depth });
        if (node.children && node.children.length) {
            node.children.forEach((c) => traverse(c, depth + 1));
        }
    };
    taskTree.value.forEach((t) => traverse(t, 0));
    return result;
});

// The server owns the filtering, so the bar edits a projection of the echoed filters and every
// change becomes a fresh visit to the list route.
const filterState = computed(() => stateFromEcho(props.filters));
const appliedQuery = computed(() => queryFromEcho(props.filters));

const exportUrl = computed(() => {
    const search = new URLSearchParams(appliedQuery.value).toString();

    return search ? `/tasks/export?${search}` : '/tasks/export';
});

// Sync local filter refs from TaskFilterBar change event
function onFilterChange(state: TaskFilterState) {
    filterProducts.value = state.product || [];
    filterStatuses.value = state.status || [];
    filterAssignees.value = state.assignee || [];
    filterSearch.value = state.q || '';
    filterReportedFrom.value = state.dates?.reported?.from || null;
    filterReportedTo.value = state.dates?.reported?.to || null;
    filterSort.value = state.sort || 'reported';
}

async function openTask(task: TaskRow) {
    selectedTask.value = task;
    showWorklog.value = false;
    detail.value = null;
    discussion.value = [];
    detailError.value = null;
    detailLoading.value = true;

    // Guards against a slower earlier response overwriting the task opened last.
    const request = ++detailRequest;
    try {
        const response = await fetch(`/tasks/${encodeURIComponent(task.external_id)}/detail`, {
            headers: { Accept: 'application/json' },
        });
        if (request !== detailRequest) return;
        if (!response.ok) {
            detailError.value = `Gagal memuat detail (server error ${response.status}). Menampilkan data tersimpan.`;
            return;
        }
        const data = await response.json();
        if (request !== detailRequest) return;
        if (data.available && data.task) {
            detail.value = data.task;
            discussion.value = data.discussion || [];
        } else {
            detailError.value = data.message || 'Detail dari TaskManager tidak tersedia. Menampilkan data tersimpan.';
        }
    } catch {
        if (request === detailRequest) {
            detailError.value = 'Gagal memuat detail dari TaskManager. Menampilkan data tersimpan.';
        }
    } finally {
        if (request === detailRequest) detailLoading.value = false;
    }
}

/** Open the detail drawer for a parent task if it is on the current page. */
function openParent(externalId: string | null | undefined) {
    if (!externalId) return;
    // Use taskMap which includes all tasks (not filtered by tree)
    const parent = taskMap.value[externalId];
    if (parent) void openTask(parent);
}

function closeTask() {
    detailRequest++;
    selectedTask.value = null;
    detail.value = null;
    discussion.value = [];
    detailError.value = null;
    detailLoading.value = false;
    showWorklog.value = false;
    showAddToPlan.value = false;
}

// Actions are queued, not sent inline: the worker delivers them and the next visit shows the result.
function queuedActionFor(taskId: number): QueuedAction | undefined {
    return props.task_actions.find((action) => action.task_id === taskId);
}

async function handleTaskAction(task: TaskRow, action: 'take' | 'dev_done' | 'worklog' | 'add_to_plan') {
    try {
        if (action === 'take') {
            await router.post(`/tasks/${encodeURIComponent(task.external_id)}/take`, {
                external_id: task.external_id,
            });
        } else if (action === 'dev_done') {
            await router.post(`/tasks/${encodeURIComponent(task.external_id)}/dev-done`, {
                external_id: task.external_id,
            });
        } else if (action === 'worklog') {
            showWorklog.value = !showWorklog.value;
        } else if (action === 'add_to_plan') {
            showWorklog.value = false;
            showAddToPlan.value = true;
        }
    } catch (err: unknown) {
        const message = err instanceof Error ? err.message : String(err);
        alert(`Gagal: ${message}`);
    }
}
function assigneeOf(task: TaskRow): string {
    return task.assignee_name || 'Unassigned';
}

const dateOnly = new Intl.DateTimeFormat('id-ID', { day: '2-digit', month: 'short', year: 'numeric' });
const dateTime = new Intl.DateTimeFormat('id-ID', {
    day: '2-digit',
    month: 'short',
    year: 'numeric',
    hour: '2-digit',
    minute: '2-digit',
});

function formatDate(value: string | null): string {
    return value ? dateOnly.format(new Date(value)) : '-';
}

function formatDateTime(value: string | null): string {
    return value ? dateTime.format(new Date(value)) : '-';
}

function handleKeydown(event: KeyboardEvent) {
    if (event.key === 'Escape') closeTask();
}
</script>

<template>
    <div class="flex flex-col gap-4" @keydown.esc="handleKeydown">
        <div class="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
            <div>
                <h1 class="text-2xl font-semibold text-zinc-900 dark:text-zinc-100">Task</h1>
                <p class="text-sm text-zinc-500 dark:text-zinc-400">
                    {{ flatTaskTree.length.toLocaleString('id-ID') }} task
                </p>
            </div>

            <div class="flex items-center gap-2">
                <a
                    :href="exportUrl"
                    class="rounded-md border border-zinc-300 bg-white px-3 py-1.5 text-sm font-medium text-zinc-700 hover:bg-zinc-50 dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-300 dark:hover:bg-zinc-800"
                >
                    Ekspor TSV
                </a>
            </div>
        </div>

        <TaskFilterBar
            :filters="filterState"
            :options="options"
            base-url="/tasks"
            mode="local"
            @change="onFilterChange"
        />

        <div
            class="overflow-hidden rounded-lg border border-zinc-200 bg-white shadow-sm dark:border-zinc-800 dark:bg-zinc-900"
        >
            <div class="overflow-x-auto">
                <table class="w-full text-xs">
                    <thead
                        class="bg-zinc-50 text-left font-medium uppercase tracking-wide text-zinc-500 dark:bg-zinc-800"
                    >
                        <tr>
                            <th class="px-2 py-1.5">Status</th>
                            <th class="px-2 py-1.5">Task ID</th>
                            <th class="px-2 py-1.5">Parent</th>
                            <th class="px-2 py-1.5">Judul</th>
                            <th class="px-2 py-1.5">Assignee</th>
                            <th class="px-2 py-1.5">Dilaporkan</th>
                            <th class="px-2 py-1.5">Dev Done</th>
                            <th class="px-2 py-1.5">QC Done</th>
                        </tr>
                    </thead>
                    <tbody class="divide-y divide-zinc-200 dark:divide-zinc-800">
                        <tr
                            v-for="task in flatTaskTree"
                            :key="task.id"
                            class="cursor-pointer hover:bg-zinc-50 dark:hover:bg-zinc-800/50"
                            @click="openTask(task)"
                        >
                            <td class="px-2 py-1.5">
                                <span
                                    class="inline-flex items-center rounded-full px-2 py-0.5 text-[11px] font-medium"
                                    :class="statusBadgeClass(task.status)"
                                    :style="{ marginLeft: `${(task._depth || 0) * 16}px` }"
                                >
                                    <span v-if="task._depth && task._depth > 0" class="tree-branch mr-1">↳ </span>
                                    {{ task.status }}
                                </span>
                            </td>
                            <td
                                class="px-2 py-1.5 font-mono text-zinc-700 dark:text-zinc-300"
                                :style="{ paddingLeft: `${(task._depth || 0) * 16 + 8}px` }"
                            >
                                {{ task.external_id }}
                            </td>
                            <td class="px-2 py-1.5">
                                <button
                                    v-if="task.parent_external_id"
                                    type="button"
                                    class="font-mono text-xs text-indigo-600 hover:text-indigo-900 dark:text-indigo-400"
                                    :title="`Buka parent ${task.parent_external_id}`"
                                    @click.stop="openParent(task.parent_external_id)"
                                >
                                    ↳ {{ task.parent_external_id }}
                                </button>
                                <span v-else class="text-zinc-300 dark:text-zinc-600">—</span>
                            </td>
                            <td
                                class="max-w-sm truncate px-2 py-1.5 text-zinc-900 dark:text-zinc-100"
                                :title="task.title"
                                :style="{ paddingLeft: `${(task._depth || 0) * 16 + 8}px` }"
                            >
                                <div>
                                    <span v-if="task._depth && task._depth > 0" class="tree-branch mr-1">↳ </span>
                                    {{ task.title }}
                                </div>
                                <div class="flex flex-wrap items-center gap-1 mt-0.5">
                                    <span
                                        class="inline-flex items-center px-1.5 py-0.5 rounded text-[10px] font-medium bg-zinc-100 text-zinc-700 dark:bg-zinc-800 dark:text-zinc-300"
                                    >
                                        {{ task.product_code }}
                                    </span>
                                    <span
                                        v-if="task.module_code"
                                        class="inline-flex items-center px-1.5 py-0.5 rounded text-[10px] font-medium bg-indigo-50 text-indigo-700 dark:bg-indigo-900/30 dark:text-indigo-300"
                                    >
                                        {{ task.module_code }}
                                    </span>
                                    <span
                                        v-if="task.type_code"
                                        class="inline-flex items-center px-1.5 py-0.5 rounded text-[10px] font-medium bg-purple-50 text-purple-700 dark:bg-purple-900/30 dark:text-purple-300"
                                    >
                                        {{ task.type_code }}
                                    </span>
                                </div>
                            </td>
                            <td class="px-2 py-1.5">
                                <div class="flex items-center gap-1.5">
                                    <span
                                        v-if="task.taken_by_user_id || task.pre_assigned_user_id"
                                        class="h-1.5 w-1.5 rounded-full"
                                        :class="task.taken_by_user_id ? 'bg-emerald-500' : 'bg-amber-500'"
                                    />
                                    <span class="text-zinc-700 dark:text-zinc-300">{{ assigneeOf(task) }}</span>
                                </div>
                            </td>
                            <td class="px-2 py-1.5 text-zinc-500">
                                {{ formatDate(task.reported_at ?? task.created_at) }}
                            </td>
                            <td class="px-2 py-1.5 text-zinc-500">{{ formatDate(task.dev_done_at) }}</td>
                            <td class="px-2 py-1.5 text-zinc-500">{{ formatDate(task.qc_done_at) }}</td>
                        </tr>
                        <tr v-if="flatTaskTree.length === 0">
                            <td colspan="8" class="px-2 py-8 text-center text-sm text-zinc-500">
                                Tidak ada task yang cocok dengan filter.
                            </td>
                        </tr>
                    </tbody>
                </table>
            </div>
        </div>

        <div v-if="selectedTask" class="fixed inset-0 z-40 flex justify-end bg-zinc-900/30" @click.self="closeTask">
            <aside class="h-full w-full max-w-md overflow-y-auto bg-white p-5 shadow-xl dark:bg-zinc-900">
                <div class="flex items-start justify-between gap-3">
                    <div>
                        <p class="font-mono text-xs text-zinc-500">{{ selectedTask.external_id }}</p>
                        <h2 class="mt-1 text-base font-semibold text-zinc-900 dark:text-zinc-100">
                            {{ selectedTask.title }}
                        </h2>
                    </div>
                    <button
                        type="button"
                        class="text-sm text-zinc-500 hover:text-zinc-900 dark:hover:text-zinc-100"
                        @click="closeTask"
                    >
                        Tutup
                    </button>
                </div>

                <dl class="mt-4 grid grid-cols-2 gap-3 text-sm">
                    <div>
                        <dt class="text-xs text-zinc-500">Status</dt>
                        <dd class="mt-0.5">
                            <span
                                class="inline-flex items-center rounded-full px-2 py-0.5 text-[11px] font-medium"
                                :class="statusBadgeClass(selectedTask.status)"
                            >
                                {{ selectedTask.status }}
                            </span>
                        </dd>
                    </div>
                    <div>
                        <dt class="text-xs text-zinc-500">Severity</dt>
                        <dd class="mt-0.5 text-zinc-900 dark:text-zinc-100">{{ selectedTask.severity_code || '-' }}</dd>
                    </div>
                    <div>
                        <dt class="text-xs text-zinc-500">Produk</dt>
                        <dd class="mt-0.5 font-mono text-zinc-900 dark:text-zinc-100">
                            {{ selectedTask.product_code }}
                        </dd>
                    </div>
                    <div>
                        <dt class="text-xs text-zinc-500">Modul</dt>
                        <dd class="mt-0.5 text-zinc-900 dark:text-zinc-100">{{ selectedTask.module_code || '-' }}</dd>
                    </div>
                    <div>
                        <dt class="text-xs text-zinc-500">Tipe</dt>
                        <dd class="mt-0.5 text-zinc-900 dark:text-zinc-100">{{ selectedTask.type_code || '-' }}</dd>
                    </div>
                    <div>
                        <dt class="text-xs text-zinc-500">Sistem</dt>
                        <dd class="mt-0.5 text-zinc-900 dark:text-zinc-100">{{ selectedTask.system }}</dd>
                    </div>
                    <div>
                        <dt class="text-xs text-zinc-500">Parent</dt>
                        <dd class="mt-0.5 text-zinc-900 dark:text-zinc-100">
                            <button
                                v-if="selectedTask.parent_external_id"
                                type="button"
                                class="font-mono text-xs text-indigo-600 hover:text-indigo-900 dark:text-indigo-400"
                                @click="openParent(selectedTask.parent_external_id)"
                            >
                                ↳ {{ selectedTask.parent_external_id }}
                            </button>
                            <span v-else>—</span>
                        </dd>
                    </div>
                    <div>
                        <dt class="text-xs text-zinc-500">Pre-assigned</dt>
                        <dd class="mt-0.5 text-zinc-900 dark:text-zinc-100">
                            {{ selectedTask.pre_assigned_user_id || '-' }}
                        </dd>
                    </div>
                    <div>
                        <dt class="text-xs text-zinc-500">Diambil oleh</dt>
                        <dd class="mt-0.5 text-zinc-900 dark:text-zinc-100">
                            {{ selectedTask.taken_by_user_id || '-' }}
                        </dd>
                    </div>
                    <div>
                        <dt class="text-xs text-zinc-500">Dilaporkan</dt>
                        <dd class="mt-0.5 text-zinc-900 dark:text-zinc-100">
                            {{ formatDateTime(selectedTask.reported_at ?? selectedTask.created_at) }}
                        </dd>
                    </div>
                    <div>
                        <dt class="text-xs text-zinc-500">Terakhir diubah</dt>
                        <dd class="mt-0.5 text-zinc-900 dark:text-zinc-100">
                            {{ formatDateTime(selectedTask.updated_at) }}
                        </dd>
                    </div>
                    <div>
                        <dt class="text-xs text-zinc-500">Dev Done</dt>
                        <dd class="mt-0.5 text-zinc-900 dark:text-zinc-100">
                            {{ formatDateTime(selectedTask.dev_done_at) }}
                        </dd>
                    </div>
                    <div>
                        <dt class="text-xs text-zinc-500">QC Done</dt>
                        <dd class="mt-0.5 text-zinc-900 dark:text-zinc-100">
                            {{ formatDateTime(selectedTask.qc_done_at) }}
                        </dd>
                    </div>
                    <div>
                        <dt class="text-xs text-zinc-500">Synced At</dt>
                        <dd class="mt-0.5 text-zinc-900 dark:text-zinc-100">
                            {{ formatDateTime(selectedTask.synced_at) }}
                        </dd>
                    </div>
                </dl>

                <!-- Full detail from TaskMgr -->
                <div class="mt-4 space-y-4 border-t border-zinc-200 pt-4 text-sm dark:border-zinc-800">
                    <div v-if="detailLoading" class="flex items-center gap-2 text-zinc-500">
                        <svg class="h-4 w-4 animate-spin" fill="none" viewBox="0 0 24 24">
                            <circle class="opacity-25" cx="12" cy="12" r="10" stroke="currentColor" stroke-width="4" />
                            <path
                                class="opacity-75"
                                fill="currentColor"
                                d="M4 12a8 8 0 018-8V0C5.373 0 0 5.373 0 12h4zm2 5.291A7.962 7.962 0 014 12H0c0 3.042 1.135 5.824 3 7.938l3-2.647z"
                            />
                        </svg>
                        <span>Memuat detail dari TaskManager…</span>
                    </div>
                    <div
                        v-else-if="detailError"
                        class="rounded-md bg-amber-50 p-3 text-amber-800 dark:bg-amber-900/30 dark:text-amber-400"
                    >
                        {{ detailError }}
                    </div>

                    <template v-if="detail">
                        <div v-if="detail.description" class="space-y-1">
                            <h5 class="font-medium text-zinc-700 dark:text-zinc-300">Deskripsi</h5>
                            <p class="whitespace-pre-wrap text-zinc-700 dark:text-zinc-300">{{ detail.description }}</p>
                        </div>

                        <div v-if="detail.notes" class="space-y-1">
                            <h5 class="font-medium text-zinc-700 dark:text-zinc-300">Catatan</h5>
                            <p class="whitespace-pre-wrap text-zinc-700 dark:text-zinc-300">{{ detail.notes }}</p>
                        </div>

                        <dl class="grid grid-cols-2 gap-3">
                            <div>
                                <dt class="text-xs text-zinc-500">Prioritas</dt>
                                <dd class="mt-0.5 text-zinc-900 dark:text-zinc-100">
                                    {{ detail.priority_code || '-' }}
                                </dd>
                            </div>
                            <div>
                                <dt class="text-xs text-zinc-500">Kompleksitas</dt>
                                <dd class="mt-0.5 text-zinc-900 dark:text-zinc-100">
                                    {{ detail.complexity_code || '-' }}
                                </dd>
                            </div>
                            <div>
                                <dt class="text-xs text-zinc-500">Iterasi</dt>
                                <dd class="mt-0.5 text-zinc-900 dark:text-zinc-100">{{ detail.iteration_count }}</dd>
                            </div>
                            <div>
                                <dt class="text-xs text-zinc-500">Diskusi</dt>
                                <dd class="mt-0.5 text-zinc-900 dark:text-zinc-100">{{ detail.discussion_count }}</dd>
                            </div>
                            <div v-if="detail.release_status">
                                <dt class="text-xs text-zinc-500">Status Rilis</dt>
                                <dd class="mt-0.5 text-zinc-900 dark:text-zinc-100">{{ detail.release_status }}</dd>
                            </div>
                            <div v-if="detail.on_hold_reason">
                                <dt class="text-xs text-zinc-500">Alasan Hold</dt>
                                <dd class="mt-0.5 text-zinc-900 dark:text-zinc-100">{{ detail.on_hold_reason }}</dd>
                            </div>
                        </dl>

                        <div v-if="detail.tags?.length" class="space-y-1">
                            <h5 class="font-medium text-zinc-700 dark:text-zinc-300">Tags</h5>
                            <div class="flex flex-wrap gap-1">
                                <span
                                    v-for="tag in detail.tags"
                                    :key="tag"
                                    class="inline-flex items-center rounded bg-zinc-100 px-2 py-0.5 text-xs font-medium text-zinc-700 dark:bg-zinc-800 dark:text-zinc-300"
                                >
                                    {{ tag }}
                                </span>
                            </div>
                        </div>

                        <div v-if="detail.links?.length" class="space-y-1">
                            <h5 class="font-medium text-zinc-700 dark:text-zinc-300">Tautan</h5>
                            <ul class="space-y-1">
                                <li v-for="link in detail.links" :key="link.url">
                                    <a
                                        :href="link.url"
                                        target="_blank"
                                        rel="noopener noreferrer"
                                        class="text-sm text-indigo-600 underline hover:text-indigo-900 dark:text-indigo-400"
                                        >{{ link.label }}</a
                                    >
                                </li>
                            </ul>
                        </div>

                        <div v-if="detail.jam_links?.length" class="space-y-1">
                            <h5 class="font-medium text-zinc-700 dark:text-zinc-300">Jam.dev</h5>
                            <ul class="space-y-1">
                                <li v-for="link in detail.jam_links" :key="link.url">
                                    <a
                                        :href="link.url"
                                        target="_blank"
                                        rel="noopener noreferrer"
                                        class="text-sm text-indigo-600 underline hover:text-indigo-900 dark:text-indigo-400"
                                        >🎥 {{ link.label }}</a
                                    >
                                </li>
                            </ul>
                        </div>

                        <div v-if="detail.attachments?.length" class="space-y-1">
                            <h5 class="font-medium text-zinc-700 dark:text-zinc-300">Lampiran</h5>
                            <ul class="space-y-1">
                                <li v-for="att in detail.attachments" :key="att.name">
                                    <span class="text-zinc-700 dark:text-zinc-300">{{ att.name }}</span>
                                    <span v-if="att.meta" class="ml-2 text-xs text-zinc-500">{{ att.meta }}</span>
                                </li>
                            </ul>
                        </div>

                        <div v-if="detail.timeline?.length" class="space-y-1">
                            <h5 class="font-medium text-zinc-700 dark:text-zinc-300">Timeline</h5>
                            <ol class="space-y-2 border-l border-zinc-200 pl-3 dark:border-zinc-700">
                                <li
                                    v-for="(entry, index) in detail.timeline"
                                    :key="`${entry.kind}-${entry.iteration}-${index}`"
                                >
                                    <p class="text-zinc-900 dark:text-zinc-100">
                                        {{ entry.kind }}
                                        <span v-if="entry.iteration > 0" class="text-xs text-zinc-500"
                                            >(iterasi {{ entry.iteration }})</span
                                        >
                                    </p>
                                    <p class="text-xs text-zinc-500">
                                        {{ formatDateTime(entry.at)
                                        }}<template v-if="entry.by_name"> · {{ entry.by_name }}</template>
                                    </p>
                                </li>
                            </ol>
                        </div>

                        <div class="space-y-2">
                            <h5 class="font-medium text-zinc-700 dark:text-zinc-300">Diskusi</h5>
                            <p v-if="discussion.length === 0" class="text-zinc-500">
                                <template v-if="detail.discussion_count > 0">
                                    {{ detail.discussion_count }} pesan diskusi tidak dapat dimuat dari TaskManager.
                                </template>
                                <template v-else>Belum ada diskusi.</template>
                            </p>
                            <ul v-else class="space-y-3">
                                <li
                                    v-for="msg in discussion"
                                    :key="msg.id"
                                    class="border-b border-zinc-200 pb-3 dark:border-zinc-800"
                                >
                                    <div class="flex items-center gap-2">
                                        <span class="font-medium text-zinc-900 dark:text-zinc-100">{{
                                            msg.author
                                        }}</span>
                                        <span class="text-xs text-zinc-500">{{ formatDateTime(msg.created_at) }}</span>
                                    </div>
                                    <p class="mt-1 whitespace-pre-wrap text-zinc-700 dark:text-zinc-300">
                                        {{ msg.text }}
                                    </p>
                                </li>
                            </ul>
                        </div>
                    </template>
                </div>

                <!-- TaskMgr Web Link & Actions -->
                <div class="mt-4 pt-4 border-t border-zinc-200 dark:border-zinc-800">
                    <div class="flex flex-wrap items-center gap-2 mb-3">
                        <a
                            :href="`https://taskmanager.apps.sismedika.com/tasks/${encodeURIComponent(selectedTask.external_id)}`"
                            target="_blank"
                            rel="noopener noreferrer"
                            class="inline-flex items-center gap-1.5 rounded-md border border-zinc-300 bg-white px-3 py-1.5 text-sm font-medium text-zinc-700 hover:bg-zinc-50 dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-300 dark:hover:bg-zinc-800"
                        >
                            <svg class="h-4 w-4" fill="none" stroke="currentColor" viewBox="0 0 24 24">
                                <path
                                    stroke-linecap="round"
                                    stroke-linejoin="round"
                                    stroke-width="2"
                                    d="M10 6H6a2 2 0 00-2 2v10a2 2 0 002 2h10a2 2 0 002-2v-4M14 4h6m0 0v6m0-6L10 14"
                                />
                            </svg>
                            Buka di TaskManager
                        </a>
                    </div>

                    <div class="flex flex-wrap items-center gap-2">
                        <button
                            type="button"
                            class="inline-flex items-center gap-1.5 rounded-md border border-zinc-300 bg-white px-3 py-1.5 text-sm font-medium text-zinc-700 hover:bg-zinc-50 dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-300 dark:hover:bg-zinc-800 disabled:opacity-50 disabled:cursor-not-allowed"
                            @click="handleTaskAction(selectedTask, 'take')"
                        >
                            <svg class="h-4 w-4" fill="none" stroke="currentColor" viewBox="0 0 24 24">
                                <path
                                    stroke-linecap="round"
                                    stroke-linejoin="round"
                                    stroke-width="2"
                                    d="M9 5H7a2 2 0 00-2 2v12a2 2 0 002 2h10a2 2 0 002-2V7a2 2 0 00-2-2h-2M9 5a2 2 0 002 2h2a2 2 0 002-2M9 5a2 2 0 012-2h2a2 2 0 012 2"
                                />
                            </svg>
                            Ambil
                        </button>

                        <button
                            type="button"
                            class="inline-flex items-center gap-1.5 rounded-md border border-zinc-300 bg-white px-3 py-1.5 text-sm font-medium text-zinc-700 hover:bg-zinc-50 dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-300 dark:hover:bg-zinc-800 disabled:opacity-50 disabled:cursor-not-allowed"
                            @click="handleTaskAction(selectedTask, 'dev_done')"
                        >
                            <svg class="h-4 w-4" fill="none" stroke="currentColor" viewBox="0 0 24 24">
                                <path
                                    stroke-linecap="round"
                                    stroke-linejoin="round"
                                    stroke-width="2"
                                    d="M5 13l4 4L19 7"
                                />
                            </svg>
                            Dev Done
                        </button>

                        <button
                            type="button"
                            class="inline-flex items-center gap-1.5 rounded-md border border-zinc-300 bg-white px-3 py-1.5 text-sm font-medium text-zinc-700 hover:bg-zinc-50 dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-300 dark:hover:bg-zinc-800 disabled:opacity-50 disabled:cursor-not-allowed"
                            @click="handleTaskAction(selectedTask, 'worklog')"
                        >
                            <svg class="h-4 w-4" fill="none" stroke="currentColor" viewBox="0 0 24 24">
                                <path
                                    stroke-linecap="round"
                                    stroke-linejoin="round"
                                    stroke-width="2"
                                    d="M12 8v13m0-13V6a2 2 0 112 2h-2m0 0v13m0-13a2 2 0 10-2 2h2"
                                />
                            </svg>
                            Worklog
                        </button>

                        <button
                            type="button"
                            class="inline-flex items-center gap-1.5 rounded-md border border-zinc-300 bg-white px-3 py-1.5 text-sm font-medium text-zinc-700 hover:bg-zinc-50 dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-300 dark:hover:bg-zinc-800 disabled:opacity-50 disabled:cursor-not-allowed"
                            @click="handleTaskAction(selectedTask, 'add_to_plan')"
                        >
                            <svg class="h-4 w-4" fill="none" stroke="currentColor" viewBox="0 0 24 24">
                                <path
                                    stroke-linecap="round"
                                    stroke-linejoin="round"
                                    stroke-width="2"
                                    d="M12 6v6m0 0v6m0-6h6m-6 0H6"
                                />
                            </svg>
                            Tambah ke Plan
                        </button>
                    </div>

                    <p
                        v-if="queuedActionFor(selectedTask.id)"
                        class="mt-3 inline-flex flex-wrap items-start gap-1.5 rounded-md px-2 py-1 text-xs font-medium"
                        :class="
                            queuedActionFor(selectedTask.id)!.status === 'failed'
                                ? 'bg-red-50 text-red-700 dark:bg-red-900/30 dark:text-red-400'
                                : 'bg-amber-50 text-amber-700 dark:bg-amber-900/30 dark:text-amber-400'
                        "
                    >
                        <span>
                            {{
                                queuedActionFor(selectedTask.id)!.status === 'failed'
                                    ? 'Gagal dikirim ke TaskMgr'
                                    : 'Menunggu TaskMgr'
                            }}
                            — {{ queuedActionFor(selectedTask.id)!.event_type }}
                        </span>
                        <span v-if="queuedActionFor(selectedTask.id)!.last_error" class="font-normal">
                            ({{ queuedActionFor(selectedTask.id)!.last_error }})
                        </span>
                    </p>

                    <WorklogPanel
                        v-if="showWorklog"
                        :external-id="selectedTask.external_id"
                        :session-ready="worklog_session"
                        :entries="worklogs"
                    />

                    <AddToPlanModal
                        v-if="showAddToPlan"
                        :task-external-id="selectedTask?.external_id"
                        :task-title="selectedTask?.title"
                        :model-value="showAddToPlan"
                        @update:model-value="showAddToPlan = $event"
                        @close="showAddToPlan = false"
                    />
                </div>
            </aside>
        </div>
    </div>
</template>
