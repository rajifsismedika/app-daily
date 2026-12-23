<script setup lang="ts">
import { ref, computed, reactive, watch, onMounted, nextTick } from 'vue';
import { router, usePage } from '@inertiajs/vue3';

import TaskFilterBar from '@/components/tasks/TaskFilterBar.vue';
import {
    UNASSIGNED,
    defaultStatusSelection,
    statusBadgeClass,
    type DateRange,
    type TaskFilterOptions,
    type TaskFilterState,
    type QuickFilterKey,
} from '@/components/tasks/filters';
import BaseTable from '@/components/ui/BaseTable.vue';
import WorklogPanel from '@/components/worklogs/WorklogPanel.vue';
import AddToPlanModal from '@/components/tasks/AddToPlanModal.vue';
import type { WorklogEntryRow } from '@/components/worklogs/worklog';
import { linkify } from '@/components/tasks/linkify';

// Type definitions
interface Product {
    id: number;
    product_code: string;
    name: string;
    category: string | null;
    is_synced: boolean;
    last_synced_at: string | null;
    created_at: string;
    updated_at: string;
}

interface TaskCache {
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
}

interface SyncRun {
    id: number;
    product_code: string | null;
    scope: string;
    status: string;
    fetched_count: number;
    upserted_count: number;
    error_message: string | null;
    started_at: string;
    finished_at: string | null;
    created_at: string;
    updated_at: string;
}

interface FilterState {
    assignees: string[];
    /** Includes the unassigned bucket; empty assignees means "everyone". */
    showUnassigned: boolean;
    statuses: string[];
    search: string;
    dateRanges: Record<string, { from: string; to: string }>;
    quickFilter?: QuickFilterKey;
}

interface TaskDetail {
    external_id: string;
    title: string;
    description: string | null;
    notes: string | null;
    status: string | null;
    product_code: string | null;
    module_code: string | null;
    type_code: string | null;
    severity_code: string | null;
    priority_code: string | null;
    complexity_code: string | null;
    first_lane_role: string | null;
    branch_source: string | null;
    iteration_count: number;
    discussion_count: number;
    is_draft: boolean;
    is_support: boolean;
    is_adhoc: boolean;
    is_on_hold: boolean;
    on_hold_reason: string | null;
    parent_external_id: string | null;
    tags: string[];
    links: TaskLink[];
    jam_links: TaskLink[];
    attachments: TaskAttachment[];
    reported_at: string | null;
    reported_by_name: string | null;
    taken_at: string | null;
    taken_by_name: string | null;
    dev_done_at: string | null;
    qa_taken_at: string | null;
    qa_taken_by_name: string | null;
    qa_done_at: string | null;
    qc_taken_at: string | null;
    qc_taken_by_name: string | null;
    qc_done_at: string | null;
    updated_at: string | null;
}

interface TaskLink {
    label: string;
    url: string;
}

interface TaskAttachment {
    name: string;
    meta: string;
}

interface DiscussionMessage {
    id: string;
    author: string;
    text: string;
    created_at: string | null;
}

interface QueuedAction {
    task_id: number;
    external_id: string;
    event_type: string;
    status: string;
    last_error: string | null;
}

const props = defineProps<{
    product: Product;
    tasks: TaskCache[];
    sync_runs: SyncRun[];
    task_actions: QueuedAction[];
    worklogs: WorklogEntryRow[];
    worklog_session: boolean;
}>();

const page = usePage();

// Reactive state
const filters = reactive<FilterState>({
    assignees: [],
    showUnassigned: false,
    statuses: [],
    search: '',
    dateRanges: {},
    quickFilter: undefined,
});

const uiState = reactive({
    selectedTask: null as TaskCache | null,
    detail: null as TaskDetail | null,
    detailMessage: null as string | null,
    discussion: [] as DiscussionMessage[],
    detailLoading: false,
    showDetailPanel: false,
    showAddToPlan: false,
    actionLoading: new Set<number>(),
    expandedParents: new Set<string>(),
    sortColumn: 'dev_done_at' as string,
    sortDirection: 'desc' as 'asc' | 'desc',
    activeTab: 'Detail' as string,
});

// Status constants
const STATUS_WORKFLOW_ORDER = [
    'open',
    'in_progress',
    'in_review',
    'dev_done',
    'qa_done',
    'qc_done',
    'closed',
    'hold',
    'deleted',
];

// Computed
const allAssignees = computed(() => {
    const ids = new Set<string>();
    props.tasks.forEach((t) => {
        if (t.taken_by_user_id) ids.add(t.taken_by_user_id);
        else if (t.pre_assigned_user_id) ids.add(t.pre_assigned_user_id);
    });
    return Array.from(ids).sort();
});

const allStatuses = computed(() => {
    const statuses = new Set<string>();
    props.tasks.forEach((t) => statuses.add(t.status));
    return Array.from(statuses).sort();
});

const allModules = computed(() => {
    const modules = new Set<string>();
    props.tasks.forEach((t) => t.module_code && modules.add(t.module_code));
    return Array.from(modules).sort();
});

// This page filters the tasks it already loaded (`/products/{code}/tasks` takes no query params),
// so the bar only reports selections and nothing round-trips to the server.
const barOptions = computed<TaskFilterOptions>(() => ({
    products: [{ code: props.product.product_code, name: props.product.name }],
    statuses: [...new Set([...allStatuses.value, 'DELETED'])],
    assignees: allAssignees.value,
}));

const barFilters = computed<TaskFilterState>(() => {
    const dates: Record<string, DateRange> = {};
    const reported = filters.dateRanges['reported_at'];
    if (reported && (reported.from || reported.to)) dates.reported = { from: reported.from, to: reported.to };

    return {
        product: [props.product.product_code],
        status: [...filters.statuses],
        assignee: [...filters.assignees, ...(filters.showUnassigned ? [UNASSIGNED] : [])],
        q: filters.search,
        dates,
        sort: 'reported',
    };
});

function applyBarFilters(state: TaskFilterState): void {
    filters.assignees = state.assignee.filter((id) => id !== UNASSIGNED);
    filters.showUnassigned = state.assignee.includes(UNASSIGNED);
    filters.statuses = state.status;
    filters.search = state.q;
    filters.quickFilter = state.quickFilter;

    const range = state.dates.reported;
    filters.dateRanges = range && (range.from || range.to) ? { reported_at: { from: range.from, to: range.to } } : {};
}

function sortCompare(a: TaskCache, b: TaskCache): number {
    let aVal = uiState.sortColumn === 'reported_at' ? reportedAt(a) : (a as any)[uiState.sortColumn];
    let bVal = uiState.sortColumn === 'reported_at' ? reportedAt(b) : (b as any)[uiState.sortColumn];

    if (uiState.sortColumn === 'status') {
        const aIdx = STATUS_WORKFLOW_ORDER.indexOf(aVal);
        const bIdx = STATUS_WORKFLOW_ORDER.indexOf(bVal);
        aVal = aIdx >= 0 ? aIdx : 999;
        bVal = bIdx >= 0 ? bIdx : 999;
    }

    if (aVal == null && bVal == null) return 0;
    if (aVal == null) return 1;
    if (bVal == null) return -1;

    const cmp = aVal < bVal ? -1 : aVal > bVal ? 1 : 0;
    return uiState.sortDirection === 'asc' ? cmp : -cmp;
}

/** Pure per-task filter predicate (own values only), shared by the count and the tree. */
function matchesFilters(t: TaskCache): boolean {
    if (filters.search.trim()) {
        const q = filters.search.trim().toLowerCase();
        const hit =
            t.external_id.toLowerCase().includes(q) ||
            t.title.toLowerCase().includes(q) ||
            (t.taken_by_user_id?.toLowerCase().includes(q) ?? false) ||
            (t.pre_assigned_user_id?.toLowerCase().includes(q) ?? false);
        if (!hit) return false;
    }

    if (filters.assignees.length > 0 || !filters.showUnassigned) {
        const assignee = t.taken_by_user_id || t.pre_assigned_user_id;
        if (!assignee) {
            if (!filters.showUnassigned) return false;
        } else if (!filters.assignees.includes(assignee)) {
            return false;
        }
    }

    // "Butuh Follow Up" is a union: status HOLD *or* the manual blocked flag.
    if (filters.quickFilter === 'need_fu') {
        const wanted = filters.statuses.map((status) => status.toLowerCase());
        if (!wanted.includes(t.status.toLowerCase()) && t.blocked !== true) return false;
    } else if (filters.statuses.length > 0) {
        const wanted = filters.statuses.map((status) => status.toLowerCase());
        if (!wanted.includes(t.status.toLowerCase())) return false;
    }

    for (const [field, range] of Object.entries(filters.dateRanges)) {
        if (!range.from && !range.to) continue;
        const dateStr = field === 'reported_at' ? reportedAt(t) : (t as any)[field];
        if (!dateStr) return false;
        const date = new Date(dateStr);
        if (range.from && date < new Date(range.from)) return false;
        if (range.to && date > new Date(range.to)) return false;
    }

    return true;
}

/** Flat list of the tasks that match the filters (used for the header count). */
const filteredTasks = computed(() => props.tasks.filter(matchesFilters));

interface TaskNode extends TaskCache {
    children: TaskNode[];
}

interface TreeRow extends TaskCache {
    _depth: number;
}

// Parent → sub-task tree, Excel-style: a task renders when it matches the filters OR has a visible
// child, so a filtered-out parent still shows as a container above its matching children. Linearized
// into rows carrying `_depth` for indentation (TaskMgr allows only one level of nesting).
const taskTree = computed<TreeRow[]>(() => {
    const map = new Map<string, TaskNode>();
    for (const task of props.tasks) map.set(task.external_id, { ...task, children: [] });

    const roots: TaskNode[] = [];
    for (const node of map.values()) {
        const parent = node.parent_external_id ? map.get(node.parent_external_id) : undefined;
        if (parent && parent !== node) parent.children.push(node);
        else roots.push(node);
    }

    const collectVisible = (node: TaskNode): boolean => {
        node.children = node.children.filter(collectVisible);
        return matchesFilters(node) || node.children.length > 0;
    };

    const visibleRoots = roots.filter(collectVisible);

    const sortTree = (nodes: TaskNode[]): void => {
        nodes.sort(sortCompare);
        nodes.forEach((node) => sortTree(node.children));
    };
    sortTree(visibleRoots);

    const rows: TreeRow[] = [];
    const flatten = (node: TaskNode, depth: number): void => {
        rows.push({ ...node, _depth: depth });
        node.children.forEach((child) => flatten(child, depth + 1));
    };
    visibleRoots.forEach((root) => flatten(root, 0));

    return rows;
});

// Formatters
const dateFormat = new Intl.DateTimeFormat('id-ID', { dateStyle: 'short', timeStyle: 'short' });
const dateOnlyFormat = new Intl.DateTimeFormat('id-ID', { dateStyle: 'short' });

function formatDate(value: string | null): string {
    return value ? dateFormat.format(new Date(value)) : '-';
}

function formatDateOnly(value: string | null): string {
    return value ? dateOnlyFormat.format(new Date(value)) : '-';
}

/** TaskMgr's report date; rows synced before the field existed fall back to the mirror insert time. */
function reportedAt(task: TaskCache): string {
    return task.reported_at ?? task.created_at;
}

function getSeverityBadgeClass(severity: string | null): string {
    if (!severity) return 'bg-zinc-100 text-zinc-800 dark:bg-zinc-800 dark:text-zinc-400';
    switch (severity.toLowerCase()) {
        case 'critical':
            return 'bg-red-100 text-red-800 dark:bg-red-900/30 dark:text-red-400';
        case 'high':
            return 'bg-orange-100 text-orange-800 dark:bg-orange-900/30 dark:text-orange-400';
        case 'medium':
            return 'bg-amber-100 text-amber-800 dark:bg-amber-900/30 dark:text-amber-400';
        case 'low':
            return 'bg-emerald-100 text-emerald-800 dark:bg-emerald-900/30 dark:text-emerald-400';
        default:
            return 'bg-zinc-100 text-zinc-800 dark:bg-zinc-800 dark:text-zinc-400';
    }
}

function getSyncStatusBadgeClass(status: string): string {
    switch (status) {
        case 'success':
            return 'bg-emerald-100 text-emerald-800 dark:bg-emerald-900/30 dark:text-emerald-400';
        case 'failed':
            return 'bg-red-100 text-red-800 dark:bg-red-900/30 dark:text-red-400';
        case 'running':
            return 'bg-amber-100 text-amber-800 dark:bg-amber-900/30 dark:text-amber-400';
        default:
            return 'bg-zinc-100 text-zinc-800 dark:bg-zinc-800 dark:text-zinc-400';
    }
}

// localStorage persistence
const STORAGE_KEY = `task-filters-${props.product.product_code}`;

function loadFilters() {
    try {
        const stored = localStorage.getItem(STORAGE_KEY);
        if (stored) {
            const parsed = JSON.parse(stored);
            Object.assign(filters, parsed);
            // Set default hidden statuses if not set
            if (filters.statuses.length === 0) {
                filters.statuses = defaultStatusSelection(allStatuses.value);
            }
        } else {
            // Default: hide DELETED only
            filters.statuses = defaultStatusSelection(allStatuses.value);
        }
    } catch {
        filters.statuses = defaultStatusSelection(allStatuses.value);
    }
}

function saveFilters() {
    try {
        localStorage.setItem(STORAGE_KEY, JSON.stringify(filters));
    } catch {
        // Ignore localStorage errors
    }
}

watch(filters, saveFilters, { deep: true });

onMounted(() => {
    loadFilters();
});

// Actions
function handleSort(column: string) {
    if (uiState.sortColumn === column) {
        uiState.sortDirection = uiState.sortDirection === 'asc' ? 'desc' : 'asc';
    } else {
        uiState.sortColumn = column;
        uiState.sortDirection = column === 'status' ? 'asc' : 'desc';
    }
}

async function openTaskDetail(task: TaskCache) {
    uiState.selectedTask = task;
    uiState.detail = null;
    uiState.detailMessage = null;
    uiState.discussion = [];
    uiState.detailLoading = true;
    uiState.showDetailPanel = true;

    try {
        // Fetch full task detail from TaskMgr (includes description, discussion, etc.)
        const response = await fetch(`/tasks/${encodeURIComponent(task.external_id)}/detail`, {
            headers: { Accept: 'application/json' },
        });
        if (response.ok) {
            const data = await response.json();
            if (data.available && data.task) {
                uiState.detail = data.task;
                uiState.discussion = data.discussion || [];
                uiState.detailMessage = null;
            } else {
                uiState.detail = null;
                uiState.discussion = [];
                uiState.detailMessage = data.message || 'Gagal memuat detail dari TaskManager';
            }
        } else {
            uiState.detailMessage = 'Server error: ' + response.status;
        }
    } catch (err) {
        console.warn('Failed to fetch task detail from TaskMgr:', err);
        uiState.detailMessage = 'Gagal memuat detail dari TaskManager';
    } finally {
        uiState.detailLoading = false;
    }
}

/** Open the detail panel for a task by its TaskMgr external id (used by parent links). */
function openTaskByExternalId(externalId: string | null | undefined) {
    if (!externalId) return;
    const task = props.tasks.find((candidate) => candidate.external_id === externalId);
    if (task) void openTaskDetail(task);
}

function closeTaskDetail() {
    uiState.showDetailPanel = false;
    uiState.selectedTask = null;
    uiState.detail = null;
    uiState.detailMessage = null;
    uiState.discussion = [];
    uiState.showAddToPlan = false;
}

// The action is queued, not sent inline: the worker delivers it and the page reload refreshes state.
async function handleTaskAction(task: TaskCache, action: 'take' | 'dev_done' | 'worklog' | 'add_to_plan') {
    uiState.actionLoading.add(task.id);
    try {
        if (action === 'take') {
            await router.post(`/products/tasks/${encodeURIComponent(task.external_id)}/take`, {
                external_id: task.external_id,
            });
        } else if (action === 'dev_done') {
            await router.post(`/products/tasks/${encodeURIComponent(task.external_id)}/dev-done`, {
                external_id: task.external_id,
            });
        } else if (action === 'worklog') {
            // The worklog tab holds the inline form and the entries already logged for this task.
            uiState.activeTab = 'Worklog';
        } else if (action === 'add_to_plan') {
            uiState.activeTab = 'Detail';
            uiState.showAddToPlan = true;
        }
    } catch (err: unknown) {
        const message = err instanceof Error ? err.message : String(err);
        alert(`Gagal: ${message}`);
    } finally {
        uiState.actionLoading.delete(task.id);
    }
}

function queuedActionFor(taskId: number): QueuedAction | undefined {
    return props.task_actions.find((action) => action.task_id === taskId);
}

async function retrySyncRun(syncRun: SyncRun) {
    if (!syncRun.product_code) return;
    await router.post('/products/sync', { product_code: syncRun.product_code }, { preserveScroll: true });
}

function exportTSV() {
    const columns = [
        '#',
        'Status',
        'Priority',
        'Task ID',
        'Title',
        'Product',
        'Module',
        'Type',
        'Severity',
        'Assignee',
        'Reported',
        'Taken',
        'Dev Done',
        'QA Done',
        'QC Done',
    ];

    const rows = filteredTasks.value.map((task, index) => [
        String(index + 1),
        task.status,
        task.severity_code || '',
        task.external_id,
        task.title.replace(/[\t\n]/g, ' '),
        task.product_code,
        task.module_code || '',
        task.type_code || '',
        task.severity_code || '',
        task.taken_by_user_id || task.pre_assigned_user_id || 'Unassigned',
        formatDateOnly(reportedAt(task)),
        task.taken_by_user_id ? formatDateOnly(task.updated_at) : '',
        formatDateOnly(task.dev_done_at),
        '', // QA Done - not in model yet
        formatDateOnly(task.qc_done_at),
    ]);

    const tsvContent = [columns.join('\t'), ...rows.map((r) => r.join('\t'))].join('\n');
    const blob = new Blob([tsvContent], { type: 'text/tab-separated-values' });
    const url = URL.createObjectURL(blob);
    const a = document.createElement('a');
    a.href = url;
    a.download = `tasks_${props.product.product_code}_${new Date().toISOString().split('T')[0]}.tsv`;
    a.click();
    URL.revokeObjectURL(url);
}

function toggleParent(taskId: string) {
    if (uiState.expandedParents.has(taskId)) {
        uiState.expandedParents.delete(taskId);
    } else {
        uiState.expandedParents.add(taskId);
    }
}

function isExpanded(taskId: string) {
    return uiState.expandedParents.has(taskId);
}

// Keyboard shortcut to close detail panel
onMounted(() => {
    window.addEventListener('keydown', handleKeydown);
    return () => window.removeEventListener('keydown', handleKeydown);
});

function handleKeydown(e: KeyboardEvent) {
    if (e.key === 'Escape' && uiState.showDetailPanel) {
        closeTaskDetail();
    }
}
</script>

<template>
    <div class="flex flex-col gap-6">
        <!-- Header -->
        <div class="flex flex-col sm:flex-row sm:items-center sm:justify-between gap-4">
            <div>
                <h1 class="text-2xl font-semibold text-zinc-900 dark:text-zinc-100">
                    Task: {{ product.product_code }} — {{ product.name }}
                </h1>
                <p class="text-sm text-zinc-500 dark:text-zinc-400 mt-1">
                    {{ filteredTasks.length }} dari {{ tasks.length }} task
                </p>
            </div>
            <div class="flex gap-2">
                <button
                    type="button"
                    @click="exportTSV"
                    class="inline-flex items-center justify-center rounded-md border border-zinc-300 bg-white px-3 py-2 text-sm font-medium text-zinc-700 shadow-sm hover:bg-zinc-50 dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-300 dark:hover:bg-zinc-800"
                >
                    <svg class="h-4 w-4 mr-2" fill="none" stroke="currentColor" viewBox="0 0 24 24">
                        <path
                            stroke-linecap="round"
                            stroke-linejoin="round"
                            stroke-width="2"
                            d="M4 16v1a3 3 0 003 3h10a3 3 0 003-3v-1m-4-4l-4 4m0 0l-4-4m4 4V4"
                        />
                    </svg>
                    Ekspor TSV
                </button>
            </div>
        </div>

        <!-- Filter Bar -->
        <TaskFilterBar
            :filters="barFilters"
            :options="barOptions"
            :base-url="`/products/${product.product_code}/tasks`"
            mode="local"
            :locked-product="product.product_code"
            :sortable="false"
            @change="applyBarFilters"
        />

        <!-- Task Table -->
        <div
            class="overflow-hidden rounded-lg border border-zinc-200 bg-white shadow-sm dark:border-zinc-800 dark:bg-zinc-900"
        >
            <BaseTable>
                <thead
                    class="bg-zinc-50 text-left text-xs font-medium tracking-wider text-zinc-500 uppercase dark:bg-zinc-800 sticky top-0"
                >
                    <tr>
                        <th class="w-10 px-4 py-3 cursor-pointer" @click="handleSort('#')">#</th>
                        <th class="w-28 px-4 py-3 cursor-pointer" @click="handleSort('status')">Status</th>
                        <th class="w-24 px-4 py-3 cursor-pointer" @click="handleSort('severity_code')">Prioritas</th>
                        <th class="w-36 px-4 py-3 cursor-pointer" @click="handleSort('external_id')">Task ID</th>
                        <th class="w-36 px-4 py-3">Parent</th>
                        <th class="px-4 py-3 cursor-pointer" @click="handleSort('title')">Judul</th>
                        <th class="w-24 px-4 py-3 cursor-pointer" @click="handleSort('severity_code')">Severity</th>
                        <th class="w-36 px-4 py-3">Assignee</th>
                        <th class="w-32 px-4 py-3 cursor-pointer" @click="handleSort('reported_at')">Dilaporkan</th>
                        <th class="w-32 px-4 py-3">Diambil</th>
                        <th class="w-32 px-4 py-3 cursor-pointer" @click="handleSort('dev_done_at')">Dev Done</th>
                        <th class="w-32 px-4 py-3">QA Done</th>
                        <th class="w-32 px-4 py-3 cursor-pointer" @click="handleSort('qc_done_at')">QC Done</th>
                        <th class="w-32 px-4 py-3">Aksi</th>
                    </tr>
                </thead>
                <tbody class="divide-y divide-zinc-200 dark:divide-zinc-800">
                    <tr
                        v-for="(task, index) in taskTree"
                        :key="task.id"
                        class="hover:bg-zinc-50 dark:hover:bg-zinc-800/50 cursor-pointer"
                        @click="openTaskDetail(task)"
                    >
                        <td class="px-4 py-3 text-zinc-900 dark:text-zinc-100">{{ index + 1 }}</td>
                        <td class="px-4 py-3">
                            <span
                                class="inline-flex items-center px-2.5 py-0.5 rounded-full text-xs font-medium"
                                :class="statusBadgeClass(task.status)"
                                :style="{ marginLeft: task._depth * 20 + 'px' }"
                            >
                                {{ task.status }}
                            </span>
                        </td>
                        <td class="px-4 py-3">
                            <span
                                v-if="task.severity_code"
                                class="inline-flex items-center px-2 py-0.5 rounded text-xs font-medium"
                                :class="getSeverityBadgeClass(task.severity_code)"
                            >
                                {{ task.severity_code }}
                            </span>
                            <span v-else class="text-zinc-400 text-xs">-</span>
                        </td>
                        <td class="px-4 py-3 font-mono text-zinc-900 dark:text-zinc-100">
                            {{ task.external_id }}
                        </td>
                        <td class="px-4 py-3">
                            <button
                                v-if="task.parent_external_id"
                                type="button"
                                class="font-mono text-xs text-indigo-600 hover:text-indigo-900 dark:text-indigo-400 dark:hover:text-indigo-300"
                                :title="`Buka parent ${task.parent_external_id}`"
                                @click.stop="openTaskByExternalId(task.parent_external_id)"
                            >
                                ↳ {{ task.parent_external_id }}
                            </button>
                            <span v-else class="text-zinc-300 dark:text-zinc-600">—</span>
                        </td>
                        <td class="px-4 py-3 text-zinc-900 dark:text-zinc-100 max-w-xs truncate">
                            <div>
                                <span
                                    v-if="task._depth > 0"
                                    class="mr-1 text-zinc-400 dark:text-zinc-500"
                                    :style="{ marginLeft: (task._depth - 1) * 20 + 'px' }"
                                    >↳</span
                                ><span :title="task.title">{{ task.title }}</span>
                            </div>
                            <div class="flex flex-wrap items-center gap-1 mt-1">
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
                        <td class="px-4 py-3">
                            <span
                                v-if="task.severity_code"
                                class="inline-flex items-center px-2 py-0.5 rounded text-xs font-medium"
                                :class="getSeverityBadgeClass(task.severity_code)"
                            >
                                {{ task.severity_code }}
                            </span>
                            <span v-else class="text-zinc-400 text-xs">-</span>
                        </td>
                        <td class="px-4 py-3">
                            <div class="flex items-center gap-2">
                                <span
                                    v-if="task.taken_by_user_id || task.pre_assigned_user_id"
                                    class="relative h-2 w-2 rounded-full"
                                    :class="task.taken_by_user_id ? 'bg-emerald-500' : 'bg-amber-500'"
                                />
                                <span class="text-zinc-900 dark:text-zinc-100 text-sm">
                                    {{ task.assignee_name || 'Unassigned' }}
                                </span>
                            </div>
                        </td>
                        <td class="px-4 py-3 text-zinc-500">{{ formatDateOnly(reportedAt(task)) }}</td>
                        <td class="px-4 py-3 text-zinc-500">
                            {{ task.taken_by_user_id ? formatDateOnly(task.updated_at) : '-' }}
                        </td>
                        <td class="px-4 py-3 text-zinc-500">{{ formatDateOnly(task.dev_done_at) }}</td>
                        <td class="px-4 py-3 text-zinc-500">-</td>
                        <td class="px-4 py-3 text-zinc-500">{{ formatDateOnly(task.qc_done_at) }}</td>
                        <td class="px-4 py-3">
                            <div class="flex items-center gap-1">
                                <button
                                    type="button"
                                    :disabled="uiState.actionLoading.has(task.id)"
                                    @click.stop="handleTaskAction(task, 'take')"
                                    class="p-1.5 rounded text-zinc-500 hover:text-zinc-700 hover:bg-zinc-100 dark:hover:bg-zinc-800 disabled:opacity-50 disabled:cursor-not-allowed"
                                    title="Ambil task"
                                >
                                    <svg class="h-4 w-4" fill="none" stroke="currentColor" viewBox="0 0 24 24">
                                        <path
                                            stroke-linecap="round"
                                            stroke-linejoin="round"
                                            stroke-width="2"
                                            d="M9 5H7a2 2 0 00-2 2v12a2 2 0 002 2h10a2 2 0 002-2V7a2 2 0 00-2-2h-2M9 5a2 2 0 002 2h2a2 2 0 002-2M9 5a2 2 0 012-2h2a2 2 0 012 2"
                                        />
                                    </svg>
                                </button>
                                <button
                                    type="button"
                                    :disabled="uiState.actionLoading.has(task.id)"
                                    @click.stop="handleTaskAction(task, 'dev_done')"
                                    class="p-1.5 rounded text-zinc-500 hover:text-zinc-700 hover:bg-zinc-100 dark:hover:bg-zinc-800 disabled:opacity-50 disabled:cursor-not-allowed"
                                    title="Tandai Dev Done"
                                >
                                    <svg class="h-4 w-4" fill="none" stroke="currentColor" viewBox="0 0 24 24">
                                        <path
                                            stroke-linecap="round"
                                            stroke-linejoin="round"
                                            stroke-width="2"
                                            d="M5 13l4 4L19 7"
                                        />
                                    </svg>
                                </button>
                                <button
                                    type="button"
                                    :disabled="uiState.actionLoading.has(task.id)"
                                    @click.stop="handleTaskAction(task, 'worklog')"
                                    class="p-1.5 rounded text-zinc-500 hover:text-zinc-700 hover:bg-zinc-100 dark:hover:bg-zinc-800 disabled:opacity-50 disabled:cursor-not-allowed"
                                    title="Tambah worklog"
                                >
                                    <svg class="h-4 w-4" fill="none" stroke="currentColor" viewBox="0 0 24 24">
                                        <path
                                            stroke-linecap="round"
                                            stroke-linejoin="round"
                                            stroke-width="2"
                                            d="M12 8v13m0-13V6a2 2 0 112 2h-2m0 0v13m0-13a2 2 0 10-2 2h2"
                                        />
                                    </svg>
                                </button>
                            </div>
                        </td>
                    </tr>
                </tbody>
            </BaseTable>

            <p v-if="filteredTasks.length === 0" class="px-4 py-8 text-center text-zinc-500">
                Tidak ada task yang cocok dengan filter.
            </p>
        </div>

        <!-- Sync Runs History -->
        <div class="rounded-lg border border-zinc-200 bg-white shadow-sm dark:border-zinc-800 dark:bg-zinc-900">
            <div class="px-4 py-3 border-b border-zinc-200 dark:border-zinc-800">
                <h2 class="text-lg font-medium text-zinc-900 dark:text-zinc-100">Riwayat Sinkronisasi Produk Ini</h2>
            </div>
            <div class="overflow-x-auto">
                <table class="w-full text-sm">
                    <thead
                        class="bg-zinc-50 text-left text-xs font-medium tracking-wider text-zinc-500 uppercase dark:bg-zinc-800"
                    >
                        <tr>
                            <th class="w-10 px-4 py-3">#</th>
                            <th class="px-4 py-3">Scope</th>
                            <th class="px-4 py-3">Status</th>
                            <th class="px-4 py-3">Diambil</th>
                            <th class="px-4 py-3">Disimpan</th>
                            <th class="px-4 py-3">Mulai</th>
                            <th class="px-4 py-3">Selesai</th>
                            <th class="px-4 py-3">Error</th>
                            <th class="w-36 px-4 py-3">Aksi</th>
                        </tr>
                    </thead>
                    <tbody class="divide-y divide-zinc-200 dark:divide-zinc-800">
                        <tr
                            v-for="(run, index) in sync_runs"
                            :key="run.id"
                            class="hover:bg-zinc-50 dark:hover:bg-zinc-800/50"
                        >
                            <td class="px-4 py-3 text-zinc-900 dark:text-zinc-100">{{ index + 1 }}</td>
                            <td class="px-4 py-3">{{ run.scope }}</td>
                            <td class="px-4 py-3">
                                <span
                                    class="inline-flex items-center px-2.5 py-0.5 rounded-full text-xs font-medium"
                                    :class="getSyncStatusBadgeClass(run.status)"
                                >
                                    {{ run.status }}
                                </span>
                            </td>
                            <td class="px-4 py-3">{{ run.fetched_count }}</td>
                            <td class="px-4 py-3">{{ run.upserted_count }}</td>
                            <td class="px-4 py-3">{{ formatDate(run.started_at) }}</td>
                            <td class="px-4 py-3">{{ formatDate(run.finished_at) }}</td>
                            <td class="px-4 py-3">
                                <span v-if="run.error_message" class="text-red-600 dark:text-red-400 text-sm">{{
                                    run.error_message
                                }}</span>
                                <span v-else class="text-zinc-400">-</span>
                            </td>
                            <td class="px-4 py-3">
                                <button
                                    type="button"
                                    @click="retrySyncRun(run)"
                                    class="font-medium text-indigo-600 hover:text-indigo-900 dark:text-indigo-400 dark:hover:text-indigo-300 text-sm"
                                >
                                    Ulangi
                                </button>
                            </td>
                        </tr>
                    </tbody>
                </table>
                <p v-if="sync_runs.length === 0" class="px-4 py-8 text-center text-zinc-500">
                    Belum ada sinkronisasi untuk produk ini.
                </p>
            </div>
        </div>

        <!-- Task Detail Panel -->
        <div
            v-if="uiState.showDetailPanel"
            class="fixed inset-0 z-50 flex items-end sm:items-center sm:justify-end"
            @click.self="closeTaskDetail"
        >
            <div class="fixed inset-0 bg-black/50" />
            <div
                class="relative w-full sm:w-96 max-h-[90vh] bg-white dark:bg-zinc-900 shadow-xl flex flex-col animate-slide-in-right"
            >
                <div class="flex items-center justify-between px-4 py-3 border-b border-zinc-200 dark:border-zinc-800">
                    <h3 class="text-lg font-medium text-zinc-900 dark:text-zinc-100">
                        {{ uiState.selectedTask?.external_id }} — {{ uiState.selectedTask?.title }}
                    </h3>
                    <button
                        type="button"
                        @click="closeTaskDetail"
                        class="p-1 rounded text-zinc-500 hover:text-zinc-700 hover:bg-zinc-100 dark:hover:bg-zinc-800"
                    >
                        <svg class="h-5 w-5" fill="none" stroke="currentColor" viewBox="0 0 24 24">
                            <path
                                stroke-linecap="round"
                                stroke-linejoin="round"
                                stroke-width="2"
                                d="M6 18L18 6M6 6l12 12"
                            />
                        </svg>
                    </button>
                </div>

                <div class="flex-1 overflow-y-auto p-4" v-if="uiState.selectedTask">
                    <!-- Tabs -->
                    <div class="border-b border-zinc-200 dark:border-zinc-800 mb-4">
                        <nav class="flex gap-4" aria-label="Tabs">
                            <button
                                v-for="tab in ['Detail', 'Diskusi', 'Worklog', 'Tags']"
                                :key="tab"
                                class="py-2 px-1 border-b-2 font-medium text-sm transition-colors"
                                :class="
                                    uiState.activeTab === tab
                                        ? 'border-indigo-500 text-indigo-600 dark:text-indigo-400'
                                        : 'border-transparent text-zinc-500 hover:text-zinc-700 dark:text-zinc-400 dark:hover:text-zinc-200'
                                "
                                @click="uiState.activeTab = tab"
                            >
                                {{ tab }}
                            </button>
                        </nav>
                    </div>

                    <!-- Detail Tab -->
                    <div v-if="uiState.activeTab === 'Detail'" class="space-y-4">
                        <!-- Loading / error notice -->
                        <div v-if="uiState.detailLoading" class="flex items-center gap-2 text-zinc-500">
                            <svg class="animate-spin h-5 w-5" fill="none" viewBox="0 0 24 24">
                                <circle
                                    class="opacity-25"
                                    cx="12"
                                    cy="12"
                                    r="10"
                                    stroke="currentColor"
                                    stroke-width="4"
                                />
                                <path
                                    class="opacity-75"
                                    fill="currentColor"
                                    d="M4 12a8 8 0 018-8V0C5.373 0 0 5.373 0 12h4zm2 5.291A7.962 7.962 0 014 12H0c0 3.042 1.135 5.824 3 7.938l3-2.647z"
                                />
                            </svg>
                            <span>Memuat detail dari TaskManager\u2026</span>
                        </div>
                        <div
                            v-else-if="uiState.detailMessage"
                            class="rounded-md bg-amber-50 p-3 text-sm text-amber-800 dark:bg-amber-900/30 dark:text-amber-400"
                        >
                            {{ uiState.detailMessage }}
                        </div>

                        <dl class="grid grid-cols-2 gap-4 text-sm">
                            <div>
                                <dt class="text-zinc-500 dark:text-zinc-400">Task ID</dt>
                                <dd class="font-medium font-mono">{{ uiState.selectedTask!.external_id }}</dd>
                            </div>
                            <div>
                                <dt class="text-zinc-500 dark:text-zinc-400">Sistem</dt>
                                <dd class="font-medium">{{ uiState.selectedTask!.system }}</dd>
                            </div>
                            <div>
                                <dt class="text-zinc-500 dark:text-zinc-400">Parent</dt>
                                <dd class="font-medium">
                                    <button
                                        v-if="uiState.selectedTask!.parent_external_id"
                                        type="button"
                                        class="font-mono text-xs text-indigo-600 hover:text-indigo-900 dark:text-indigo-400 dark:hover:text-indigo-300"
                                        @click="openTaskByExternalId(uiState.selectedTask!.parent_external_id)"
                                    >
                                        ↳ {{ uiState.selectedTask!.parent_external_id }}
                                    </button>
                                    <span v-else class="text-zinc-400">—</span>
                                </dd>
                            </div>
                            <div>
                                <dt class="text-zinc-500 dark:text-zinc-400">Status</dt>
                                <dd class="font-medium">
                                    <span
                                        class="inline-flex items-center px-2.5 py-0.5 rounded-full text-xs font-medium"
                                        :class="statusBadgeClass(uiState.selectedTask!.status)"
                                    >
                                        {{ uiState.selectedTask!.status }}
                                    </span>
                                </dd>
                            </div>
                            <div>
                                <dt class="text-zinc-500 dark:text-zinc-400">Blocked</dt>
                                <dd class="font-medium">
                                    <span
                                        class="inline-flex items-center px-2 py-0.5 rounded text-xs font-medium"
                                        :class="
                                            uiState.selectedTask!.blocked
                                                ? 'bg-red-100 text-red-800 dark:bg-red-900/30 dark:text-red-400'
                                                : 'bg-emerald-100 text-emerald-800 dark:bg-emerald-900/30 dark:text-emerald-400'
                                        "
                                    >
                                        {{ uiState.selectedTask!.blocked ? 'Ya' : 'Tidak' }}
                                    </span>
                                </dd>
                            </div>
                            <div>
                                <dt class="text-zinc-500 dark:text-zinc-400">Severity</dt>
                                <dd class="font-medium">
                                    <span
                                        v-if="uiState.selectedTask!.severity_code"
                                        class="inline-flex items-center px-2 py-0.5 rounded text-xs font-medium"
                                        :class="getSeverityBadgeClass(uiState.selectedTask!.severity_code)"
                                    >
                                        {{ uiState.selectedTask!.severity_code }}
                                    </span>
                                    <span v-else class="text-zinc-400">-</span>
                                </dd>
                            </div>
                            <div>
                                <dt class="text-zinc-500 dark:text-zinc-400">Tipe</dt>
                                <dd class="font-medium">{{ uiState.selectedTask!.type_code || '-' }}</dd>
                            </div>
                            <div>
                                <dt class="text-zinc-500 dark:text-zinc-400">Modul</dt>
                                <dd class="font-medium">{{ uiState.selectedTask!.module_code || '-' }}</dd>
                            </div>
                            <div>
                                <dt class="text-zinc-500 dark:text-zinc-400">Produk</dt>
                                <dd class="font-medium font-mono">{{ uiState.selectedTask!.product_code }}</dd>
                            </div>
                            <div>
                                <dt class="text-zinc-500 dark:text-zinc-400">Assignee</dt>
                                <dd class="font-medium">
                                    {{ uiState.selectedTask!.assignee_name || 'Unassigned' }}
                                </dd>
                            </div>
                            <div>
                                <dt class="text-zinc-500 dark:text-zinc-400">Pre-assigned</dt>
                                <dd class="font-medium">{{ uiState.selectedTask!.pre_assigned_user_id || '-' }}</dd>
                            </div>
                            <div>
                                <dt class="text-zinc-500 dark:text-zinc-400">Dilaporkan</dt>
                                <dd class="font-medium">{{ formatDate(reportedAt(uiState.selectedTask!)) }}</dd>
                            </div>
                            <div>
                                <dt class="text-zinc-500 dark:text-zinc-400">Diambil</dt>
                                <dd class="font-medium">
                                    {{
                                        uiState.selectedTask!.taken_by_user_id
                                            ? formatDate(uiState.selectedTask!.updated_at)
                                            : '-'
                                    }}
                                </dd>
                            </div>
                            <div>
                                <dt class="text-zinc-500 dark:text-zinc-400">Dev Done</dt>
                                <dd class="font-medium">{{ formatDate(uiState.selectedTask!.dev_done_at) }}</dd>
                            </div>
                            <div>
                                <dt class="text-zinc-500 dark:text-zinc-400">QC Done</dt>
                                <dd class="font-medium">{{ formatDate(uiState.selectedTask!.qc_done_at) }}</dd>
                            </div>
                            <div>
                                <dt class="text-zinc-500 dark:text-zinc-400">Synced At</dt>
                                <dd class="font-medium">{{ formatDate(uiState.selectedTask!.synced_at) }}</dd>
                            </div>
                            <div>
                                <dt class="text-zinc-500 dark:text-zinc-400">Terakhir Update</dt>
                                <dd class="font-medium">{{ formatDate(uiState.selectedTask!.updated_at) }}</dd>
                            </div>
                        </dl>

                        <div>
                            <h4 class="font-medium text-zinc-900 dark:text-zinc-100 mb-2">Judul</h4>
                            <p class="text-zinc-700 dark:text-zinc-300">{{ uiState.selectedTask!.title }}</p>
                        </div>

                        <!-- Live TaskMgr detail (when available) -->
                        <div v-if="uiState.detail" class="space-y-4 pt-4 border-t border-zinc-200 dark:border-zinc-800">
                            <h4 class="font-medium text-zinc-900 dark:text-zinc-100">Detail dari TaskManager</h4>

                            <div v-if="uiState.detail.description" class="space-y-1">
                                <h5 class="font-medium text-zinc-700 dark:text-zinc-300">Deskripsi</h5>
                                <p class="whitespace-pre-wrap text-zinc-700 dark:text-zinc-300">
                                    <template v-for="(seg, i) in linkify(uiState.detail.description)" :key="i">
                                        <a
                                            v-if="seg.type === 'link'"
                                            :href="seg.href"
                                            target="_blank"
                                            rel="noopener noreferrer"
                                            class="text-indigo-600 underline hover:text-indigo-800 dark:text-indigo-400 dark:hover:text-indigo-300"
                                            >{{ seg.text }}</a
                                        >
                                        <template v-else>{{ seg.text }}</template>
                                    </template>
                                </p>
                            </div>

                            <div v-if="uiState.detail.notes" class="space-y-1">
                                <h5 class="font-medium text-zinc-700 dark:text-zinc-300">Catatan</h5>
                                <p class="whitespace-pre-wrap text-zinc-700 dark:text-zinc-300">
                                    {{ uiState.detail.notes }}
                                </p>
                            </div>

                            <dl class="grid grid-cols-2 gap-4 text-sm" v-if="uiState.detail">
                                <div>
                                    <dt class="text-zinc-500 dark:text-zinc-400">Prioritas</dt>
                                    <dd class="font-medium">{{ uiState.detail.priority_code || '-' }}</dd>
                                </div>
                                <div>
                                    <dt class="text-zinc-500 dark:text-zinc-400">Kompleksitas</dt>
                                    <dd class="font-medium">{{ uiState.detail.complexity_code || '-' }}</dd>
                                </div>
                                <div>
                                    <dt class="text-zinc-500 dark:text-zinc-400">Iterasi</dt>
                                    <dd class="font-medium">{{ uiState.detail.iteration_count }}</dd>
                                </div>
                                <div>
                                    <dt class="text-zinc-500 dark:text-zinc-400">Discussion Count</dt>
                                    <dd class="font-medium">{{ uiState.detail.discussion_count }}</dd>
                                </div>
                            </dl>

                            <div v-if="uiState.detail.tags.length" class="space-y-1">
                                <h5 class="font-medium text-zinc-700 dark:text-zinc-300">Tags</h5>
                                <div class="flex flex-wrap gap-1">
                                    <span
                                        v-for="tag in uiState.detail.tags"
                                        :key="tag"
                                        class="inline-flex items-center px-2 py-0.5 rounded text-xs font-medium bg-zinc-100 text-zinc-700 dark:bg-zinc-800 dark:text-zinc-300"
                                    >
                                        {{ tag }}
                                    </span>
                                </div>
                            </div>

                            <div v-if="uiState.detail.links.length" class="space-y-1">
                                <h5 class="font-medium text-zinc-700 dark:text-zinc-300">Tautan</h5>
                                <ul class="space-y-1">
                                    <li v-for="link in uiState.detail.links" :key="link.url">
                                        <a
                                            :href="link.url"
                                            target="_blank"
                                            rel="noopener noreferrer"
                                            class="text-indigo-600 hover:text-indigo-900 dark:text-indigo-400 dark:hover:text-indigo-300 text-sm underline"
                                        >
                                            {{ link.label }}
                                        </a>
                                    </li>
                                </ul>
                            </div>

                            <div v-if="uiState.detail.jam_links.length" class="space-y-1">
                                <h5 class="font-medium text-zinc-700 dark:text-zinc-300">Jam.dev</h5>
                                <ul class="space-y-1">
                                    <li v-for="link in uiState.detail.jam_links" :key="link.url">
                                        <a
                                            :href="link.url"
                                            target="_blank"
                                            rel="noopener noreferrer"
                                            class="text-indigo-600 hover:text-indigo-900 dark:text-indigo-400 dark:hover:text-indigo-300 text-sm underline"
                                        >
                                            🎥 {{ link.label }}
                                        </a>
                                    </li>
                                </ul>
                            </div>

                            <div v-if="uiState.detail.attachments.length" class="space-y-1">
                                <h5 class="font-medium text-zinc-700 dark:text-zinc-300">Lampiran</h5>
                                <ul class="space-y-1">
                                    <li v-for="att in uiState.detail.attachments" :key="att.name">
                                        <span class="text-zinc-700 dark:text-zinc-300">{{ att.name }}</span>
                                        <span v-if="att.meta" class="ml-2 text-xs text-zinc-500 dark:text-zinc-400">{{
                                            att.meta
                                        }}</span>
                                    </li>
                                </ul>
                            </div>
                        </div>

                        <!-- TaskMgr Web Link & Actions -->
                        <div class="pt-4 border-t border-zinc-200 dark:border-zinc-800">
                            <div class="flex flex-wrap items-center gap-2 mb-3">
                                <a
                                    :href="`https://taskmanager.apps.sismedika.com/tasks/${encodeURIComponent(uiState.selectedTask!.external_id)}`"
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
                                    :disabled="uiState.actionLoading.has(uiState.selectedTask!.id)"
                                    @click="handleTaskAction(uiState.selectedTask!, 'take')"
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
                                    :disabled="uiState.actionLoading.has(uiState.selectedTask!.id)"
                                    @click="handleTaskAction(uiState.selectedTask!, 'dev_done')"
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
                                    :disabled="uiState.actionLoading.has(uiState.selectedTask!.id)"
                                    @click="handleTaskAction(uiState.selectedTask!, 'worklog')"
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
                                    :disabled="uiState.actionLoading.has(uiState.selectedTask!.id)"
                                    @click="handleTaskAction(uiState.selectedTask!, 'add_to_plan')"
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
                                v-if="queuedActionFor(uiState.selectedTask!.id)"
                                class="mt-3 inline-flex flex-wrap items-start gap-1.5 rounded-md px-2 py-1 text-xs font-medium"
                                :class="
                                    queuedActionFor(uiState.selectedTask!.id)!.status === 'failed'
                                        ? 'bg-red-50 text-red-700 dark:bg-red-900/30 dark:text-red-400'
                                        : 'bg-amber-50 text-amber-700 dark:bg-amber-900/30 dark:text-amber-400'
                                "
                            >
                                <span>
                                    {{
                                        queuedActionFor(uiState.selectedTask!.id)!.status === 'failed'
                                            ? 'Gagal dikirim ke TaskMgr'
                                            : 'Menunggu TaskMgr'
                                    }}
                                    — {{ queuedActionFor(uiState.selectedTask!.id)!.event_type }}
                                </span>
                                <span v-if="queuedActionFor(uiState.selectedTask!.id)!.last_error" class="font-normal">
                                    ({{ queuedActionFor(uiState.selectedTask!.id)!.last_error }})
                                </span>
                            </p>
                        </div>
                    </div>

                    <!-- Diskusi Tab -->
                    <div v-if="uiState.activeTab === 'Diskusi'" class="space-y-4">
                        <div v-if="uiState.detailLoading" class="flex items-center gap-2 text-zinc-500">
                            <svg class="animate-spin h-5 w-5" fill="none" viewBox="0 0 24 24">
                                <circle
                                    class="opacity-25"
                                    cx="12"
                                    cy="12"
                                    r="10"
                                    stroke="currentColor"
                                    stroke-width="4"
                                />
                                <path
                                    class="opacity-75"
                                    fill="currentColor"
                                    d="M4 12a8 8 0 018-8V0C5.373 0 0 5.373 0 12h4zm2 5.291A7.962 7.962 0 014 12H0c0 3.042 1.135 5.824 3 7.938l3-2.647z"
                                />
                            </svg>
                            <span>Memuat diskusi dari TaskManager\u2026</span>
                        </div>
                        <div v-else-if="uiState.discussion.length === 0" class="text-center py-8 text-zinc-500">
                            <p
                                v-if="uiState.detail?.discussion_count && uiState.detail.discussion_count > 0"
                                class="text-sm"
                            >
                                {{ uiState.detail.discussion_count }} pesan diskusi tidak dapat dimuat dari TaskManager.
                            </p>
                            <p v-else>Belum ada diskusi.</p>
                        </div>
                        <ul v-else class="space-y-3">
                            <li
                                v-for="msg in uiState.discussion"
                                :key="msg.id"
                                class="border-b border-zinc-200 dark:border-zinc-800 pb-3"
                            >
                                <div class="flex items-start gap-3">
                                    <div
                                        class="flex-shrink-0 w-8 h-8 rounded-full bg-indigo-100 dark:bg-indigo-900/30 flex items-center justify-center"
                                    >
                                        <span class="text-xs font-medium text-indigo-600 dark:text-indigo-400">
                                            {{ msg.author.charAt(0).toUpperCase() }}
                                        </span>
                                    </div>
                                    <div class="flex-1 min-w-0">
                                        <div class="flex items-center gap-2">
                                            <span class="font-medium text-zinc-900 dark:text-zinc-100">{{
                                                msg.author
                                            }}</span>
                                            <span class="text-xs text-zinc-500 dark:text-zinc-400">{{
                                                msg.created_at ? formatDate(msg.created_at) : ''
                                            }}</span>
                                        </div>
                                        <p class="text-zinc-700 dark:text-zinc-300 mt-1 whitespace-pre-wrap">
                                            {{ msg.text }}
                                        </p>
                                    </div>
                                </div>
                            </li>
                        </ul>
                    </div>

                    <!-- Worklog Tab -->
                    <div v-if="uiState.activeTab === 'Worklog'">
                        <WorklogPanel
                            :external-id="uiState.selectedTask!.external_id"
                            :session-ready="worklog_session"
                            :entries="worklogs"
                        />
                    </div>

                    <!-- Tags Tab (stub) -->
                    <div v-if="uiState.activeTab === 'Tags'" class="text-center py-8 text-zinc-500">
                        Belum tersedia — butuh tags (blocker, sprint, custom dates)
                    </div>
                </div>

                <AddToPlanModal
                    v-if="uiState.showAddToPlan"
                    :task-external-id="uiState.selectedTask?.external_id ?? ''"
                    :task-title="uiState.selectedTask?.title ?? ''"
                    :model-value="uiState.showAddToPlan"
                    @update:model-value="uiState.showAddToPlan = $event"
                    @close="uiState.showAddToPlan = false"
                />
            </div>
        </div>
    </div>
</template>

<style scoped>
@keyframes slideDown {
    from {
        opacity: 0;
        transform: translateY(-10px);
    }
    to {
        opacity: 1;
        transform: translateY(0);
    }
}

@keyframes slideInRight {
    from {
        opacity: 0;
        transform: translateX(100%);
    }
    to {
        opacity: 1;
        transform: translateX(0);
    }
}

.animate-slide-down {
    animation: slideDown 0.2s ease-out;
}

.animate-slide-in-right {
    animation: slideInRight 0.2s ease-out;
}
</style>
