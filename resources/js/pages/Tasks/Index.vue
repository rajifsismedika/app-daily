<script setup lang="ts">
import { computed, nextTick, ref } from 'vue';
import { router } from '@inertiajs/vue3';

import TaskFilterBar from '@/components/tasks/TaskFilterBar.vue';
import WorklogPanel from '@/components/worklogs/WorklogPanel.vue';
import AddToPlanModal from '@/components/tasks/AddToPlanModal.vue';
import type { WorklogEntryRow } from '@/components/worklogs/worklog';
import type { AuthUser } from '@/types/inertia';
import {
    queryFromEcho,
    stateFromEcho,
    statusBadgeClass,
    taskActionClass,
    taskPillBase,
    taskPillClass,
    type TaskFilterOptions,
    type TaskFiltersEcho,
} from '@/components/tasks/filters';
import { flattenTaskTree } from '@/components/tasks/tree';
import { linkify } from '@/components/tasks/linkify';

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
    assignee_name: string | null;
    reported_by_name: string | null;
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
    _depth?: number;
}

interface QueuedAction {
    task_id: number;
    external_id: string;
    event_type: string;
    status: string;
    last_error: string | null;
}

interface EmployeeOption {
    id: number;
    name: string;
    taskmgr_user_id: string;
}

const props = defineProps<{
    tasks: TaskRow[];
    filters: TaskFiltersEcho;
    options: TaskFilterOptions;
    task_actions: QueuedAction[];
    worklogs: WorklogEntryRow[];
    worklog_session: boolean;
    can_add_to_plan: boolean;
    can_take_over: boolean;
    can_assign: boolean;
    can_sync_products: boolean;
    employees: EmployeeOption[];
    current_taskmgr_user_id: string | null;
    auth: AuthUser | null;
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
    taken_by_name?: string | null;
    pre_assigned_name?: string | null;
    qa_done_at?: string | null;
    qc_done_at?: string | null;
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

interface AssignmentEvent {
    field: string;
    from_user_id: string | null;
    from_name: string | null;
    to_user_id: string | null;
    to_name: string | null;
    source: string;
    detected_at: string;
}

interface TaskDetailResponse {
    available: boolean;
    message: string | null;
    task: TaskDetail | null;
    discussion: DiscussionMessage[];
    assignment_events: AssignmentEvent[];
    stale: boolean;
    cached_at: string | null;
}

const selectedTask = ref<TaskRow | null>(null);
const assignmentEvents = ref<AssignmentEvent[]>([]);
const detail = ref<TaskDetail | null>(null);
const discussion = ref<DiscussionMessage[]>([]);
const detailLoading = ref(false);
const detailError = ref<string | null>(null);
const detailStale = ref<string | null>(null);
let detailRequest = 0;
const showWorklog = ref(false);
const showAddToPlan = ref(false);
const showAssign = ref(false);
const assignTargetId = ref<number | null>(null);
const assignSelect = ref<HTMLSelectElement | null>(null);
const syncing = ref(false);

async function syncFilteredProducts(): Promise<void> {
    const productCodes = filterState.value.product;
    if (productCodes.length === 0) return;

    syncing.value = true;
    try {
        await router.post('/products/batch-sync', { product_codes: productCodes }, { preserveScroll: true });
    } finally {
        syncing.value = false;
    }
}

// The server owns filtering, ordering and ancestor inclusion; the page only renders `props.tasks`
// and the filter bar edits a projection of the echoed filters.
const taskMap = computed(() => {
    const map: Record<string, TaskRow> = {};
    props.tasks.forEach((task) => {
        map[task.external_id] = task;
    });
    return map;
});

const flatTaskTree = computed(() => flattenTaskTree(props.tasks));

const filterState = computed(() => stateFromEcho(props.filters));
const appliedQuery = computed(() => queryFromEcho(props.filters));

const exportUrl = computed(() => {
    const search = new URLSearchParams(appliedQuery.value).toString();

    return search ? `/tasks/export?${search}` : '/tasks/export';
});

async function openTask(task: TaskRow) {
    selectedTask.value = task;
    showWorklog.value = false;
    showAddToPlan.value = false;
    showAssign.value = false;
    assignTargetId.value = null;
    detail.value = null;
    discussion.value = [];
    assignmentEvents.value = [];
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
        const data: TaskDetailResponse = await response.json();
        if (request !== detailRequest) return;
        assignmentEvents.value = data.assignment_events || [];
        detailStale.value = null;
        if (data.available && data.task) {
            detail.value = data.task;
            discussion.value = data.discussion || [];
            if (data.stale && data.cached_at) {
                detailStale.value = `TaskManager tidak dapat dihubungi. Data terakhir dari TaskManager: ${formatDateTime(data.cached_at)}.`;
            }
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
    assignmentEvents.value = [];
    detailError.value = null;
    detailStale.value = null;
    detailLoading.value = false;
    showWorklog.value = false;
    showAddToPlan.value = false;
    showAssign.value = false;
    assignTargetId.value = null;
}

// Actions are queued, not sent inline: the worker delivers them and the next visit shows the result.
function queuedActionFor(taskId: number): QueuedAction | undefined {
    return props.task_actions.find((action) => action.task_id === taskId);
}

type TaskActionKind = 'take' | 'takeover' | 'assign' | 'dev_done' | 'worklog' | 'add_to_plan';

async function handleTaskAction(task: TaskRow, action: TaskActionKind) {
    try {
        if (action === 'take') {
            await router.post(`/tasks/${encodeURIComponent(task.external_id)}/take`, {
                external_id: task.external_id,
            });
        } else if (action === 'takeover') {
            if (!confirm(`Ambil alih task ${task.external_id} dari ${takerLabel(task)}?`)) {
                return;
            }
            await router.post(`/tasks/${encodeURIComponent(task.external_id)}/takeover`, {
                external_id: task.external_id,
            });
        } else if (action === 'dev_done') {
            await router.post(`/tasks/${encodeURIComponent(task.external_id)}/dev-done`, {
                external_id: task.external_id,
            });
        } else if (action === 'worklog') {
            showAssign.value = false;
            showWorklog.value = !showWorklog.value;
        } else if (action === 'add_to_plan') {
            showAssign.value = false;
            showWorklog.value = false;
            showAddToPlan.value = true;
        }
    } catch (err: unknown) {
        const message = err instanceof Error ? err.message : String(err);
        alert(`Gagal: ${message}`);
    }
}

function isSelected(task: TaskRow): boolean {
    return selectedTask.value?.id === task.id;
}

/** TaskMgr /take only accepts REPORTED; IN_DEV/HOLD answer 409, so do not offer it. */
function canTake(task: TaskRow): boolean {
    return task.status === 'REPORTED' && !task.taken_by_user_id && !hasPendingAction(task);
}

/** Someone else holds the task in IN_DEV, so TaskMgr's web takeover-dev form can be posted. */
function canTakeOver(task: TaskRow): boolean {
    return (
        props.can_take_over &&
        !!props.current_taskmgr_user_id &&
        !!task.taken_by_user_id &&
        task.taken_by_user_id !== props.current_taskmgr_user_id &&
        task.status === 'IN_DEV' &&
        !hasPendingAction(task)
    );
}

function takerLabel(task: TaskRow): string {
    return task.taken_by_name || task.taken_by_user_id || '-';
}

/** TaskMgr's web assignment form only covers the dev lane: REPORTED or IN_DEV. */
function canAssign(task: TaskRow): boolean {
    return props.can_assign && (task.status === 'REPORTED' || task.status === 'IN_DEV') && !hasPendingAction(task);
}

async function submitAssign(task: TaskRow) {
    const employee = props.employees.find((option) => option.id === assignTargetId.value);
    if (!employee) return;
    if (!confirm(`Tugaskan task ${task.external_id} ke ${employee.name}?`)) {
        return;
    }
    try {
        await router.post(`/tasks/${encodeURIComponent(task.external_id)}/assign`, {
            external_id: task.external_id,
            target_employee_id: employee.id,
        });
    } catch (err: unknown) {
        const message = err instanceof Error ? err.message : String(err);
        alert(`Gagal: ${message}`);
    }
}

/** A failed send must not block the row forever; only pending/sending actions do. */
function hasPendingAction(task: TaskRow): boolean {
    const action = queuedActionFor(task.id);
    return !!action && action.status !== 'failed';
}

function eventLabel(event: AssignmentEvent): string {
    const field = event.field === 'taken_by' ? 'Diambil' : 'Pre-assign';
    const from = event.from_name ?? '—';
    const to = event.to_name ?? '—';

    return `${field}: ${from} → ${to}`;
}

function canDevDone(task: TaskRow): boolean {
    // IN_DEV: selalu tampilkan tombol Dev Done (termasuk setelah QA reject, dev_done_at sudah terisi tapi status kembali IN_DEV)
    // DEV_DONE: sudah done, jangan tampilkan
    return task.status === 'IN_DEV' && !hasPendingAction(task);
}

/** Row buttons select the row first so the drawer hosts the worklog, plan and assign panels. */
function rowAction(task: TaskRow, action: TaskActionKind) {
    if (action === 'assign') {
        if (!isSelected(task)) void openTask(task);
        showWorklog.value = false;
        showAddToPlan.value = false;
        showAssign.value = true;
        void nextTick(() => assignSelect.value?.focus());
        return;
    }
    if (action === 'worklog' || action === 'add_to_plan') {
        if (!isSelected(task)) void openTask(task);
        showAssign.value = false;
        showWorklog.value = action === 'worklog';
        showAddToPlan.value = action === 'add_to_plan';
        return;
    }
    void handleTaskAction(task, action);
}

const dateOnly = new Intl.DateTimeFormat('id-ID', {
    day: '2-digit',
    month: 'short',
    year: 'numeric',
});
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

const actionButtonBase = 'inline-flex items-center gap-1.5 rounded-md border px-2.5 py-1 text-xs font-medium';

/** Names come from the users mirror; the id is only a last resort so an owner is never shown as empty. */
const takenByName = computed(
    () =>
        selectedTask.value?.taken_by_name ||
        detail.value?.taken_by_name ||
        selectedTask.value?.taken_by_user_id ||
        null,
);
const preAssignedName = computed(
    () =>
        selectedTask.value?.pre_assigned_name ||
        detail.value?.pre_assigned_name ||
        selectedTask.value?.pre_assigned_user_id ||
        null,
);

function initials(name: string | null): string {
    const parts = (name ?? '').trim().split(/\s+/).filter(Boolean);

    return ((parts[0]?.[0] ?? '?') + (parts.length > 1 ? parts[parts.length - 1][0] : '')).toUpperCase();
}

const dateRows = computed(() => {
    const task = selectedTask.value;
    if (!task) return [];
    const rows = [
        { label: 'Terakhir diubah', value: task.updated_at },
        { label: 'Dev Done', value: task.dev_done_at },
        { label: 'QA Done', value: detail.value?.qa_done_at },
        { label: 'QC Done', value: task.qc_done_at ?? detail.value?.qc_done_at },
        { label: 'Synced At', value: task.synced_at },
    ];

    return rows.filter((row) => row.value).map((row) => ({ label: row.label, value: formatDateTime(row.value!) }));
});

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
                <button
                    v-if="props.can_sync_products && filterState.product.length > 0"
                    type="button"
                    :disabled="syncing"
                    class="rounded-md bg-indigo-600 px-3 py-1.5 text-sm font-medium text-white hover:bg-indigo-700 disabled:cursor-not-allowed disabled:opacity-40"
                    @click="syncFilteredProducts"
                >
                    <span v-if="syncing">Sinkronisasi...</span>
                    <span v-else>Sinkronisasi Produk Terpilih</span>
                </button>
            </div>
        </div>

        <TaskFilterBar :filters="filterState" :options="options" base-url="/tasks" mode="url" />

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
                            <th class="px-2 py-1.5">Pelapor</th>
                            <th class="px-2 py-1.5">Dilaporkan</th>
                            <th class="px-2 py-1.5">Dev Done</th>
                            <th class="px-2 py-1.5">QC Done</th>
                            <th
                                class="sticky right-0 z-10 bg-zinc-50 px-2 py-1.5 shadow-[-1px_0_0_0_theme(colors.zinc.200)] dark:bg-zinc-800 dark:shadow-[-1px_0_0_0_theme(colors.zinc.700)]"
                            >
                                Aksi
                            </th>
                        </tr>
                    </thead>
                    <tbody class="divide-y divide-zinc-200 dark:divide-zinc-800">
                        <tr
                            v-for="task in flatTaskTree"
                            :key="task.id"
                            class="group cursor-pointer hover:bg-zinc-50 dark:hover:bg-zinc-800/50"
                            :class="isSelected(task) ? 'bg-indigo-50 dark:bg-indigo-950' : ''"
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
                                    <span :class="[taskPillBase, taskPillClass.product]">
                                        {{ task.product_code }}
                                    </span>
                                    <span v-if="task.module_code" :class="[taskPillBase, taskPillClass.module]">
                                        {{ task.module_code }}
                                    </span>
                                    <span v-if="task.type_code" :class="[taskPillBase, taskPillClass.type]">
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
                                    <span class="text-zinc-700 dark:text-zinc-300">{{ task.assignee_name }}</span>
                                </div>
                            </td>
                            <td class="px-2 py-1.5 text-zinc-700 dark:text-zinc-300">
                                {{ task.reported_by_name }}
                            </td>
                            <td class="px-2 py-1.5 text-zinc-500">
                                {{ formatDate(task.reported_at ?? task.created_at) }}
                            </td>
                            <td class="px-2 py-1.5 text-zinc-500">
                                {{ formatDate(task.dev_done_at) }}
                            </td>
                            <td class="px-2 py-1.5 text-zinc-500">
                                {{ formatDate(task.qc_done_at) }}
                            </td>
                            <td
                                class="sticky right-0 z-10 whitespace-nowrap px-2 py-1.5 border-l border-zinc-200 dark:border-zinc-700"
                                :class="
                                    isSelected(task)
                                        ? 'bg-indigo-50 dark:bg-indigo-950'
                                        : 'bg-white group-hover:bg-zinc-50 dark:bg-zinc-900 dark:group-hover:bg-zinc-800'
                                "
                            >
                                <div class="flex items-center gap-1">
                                    <button
                                        type="button"
                                        class="group/tip relative inline-flex h-6 w-6 items-center justify-center rounded border"
                                        :class="taskActionClass.take"
                                        aria-label="Ambil task"
                                        v-if="canTake(task)"
                                        @click.stop="rowAction(task, 'take')"
                                    >
                                        <svg
                                            class="h-3.5 w-3.5"
                                            viewBox="0 0 24 24"
                                            fill="none"
                                            stroke="currentColor"
                                            stroke-width="2"
                                            stroke-linecap="round"
                                            stroke-linejoin="round"
                                            aria-hidden="true"
                                        >
                                            <path d="M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2" />
                                            <circle cx="9" cy="7" r="4" />
                                            <path d="M19 8v6M22 11h-6" />
                                        </svg>
                                        <span
                                            class="pointer-events-none absolute bottom-full right-0 z-30 mb-1 hidden whitespace-nowrap rounded bg-zinc-900 px-1.5 py-0.5 text-[11px] font-medium text-white shadow group-hover/tip:block group-focus-visible/tip:block dark:bg-zinc-100 dark:text-zinc-900"
                                            >Ambil task</span
                                        >
                                    </button>
                                    <button
                                        type="button"
                                        class="group/tip relative inline-flex h-6 w-6 items-center justify-center rounded border"
                                        :class="taskActionClass.takeover"
                                        :aria-label="`Ambil alih dari ${takerLabel(task)}`"
                                        v-if="canTakeOver(task)"
                                        @click.stop="rowAction(task, 'takeover')"
                                    >
                                        <svg
                                            class="h-3.5 w-3.5"
                                            viewBox="0 0 24 24"
                                            fill="none"
                                            stroke="currentColor"
                                            stroke-width="2"
                                            stroke-linecap="round"
                                            stroke-linejoin="round"
                                            aria-hidden="true"
                                        >
                                            <path d="m17 2 4 4-4 4" />
                                            <path d="M3 11v-1a4 4 0 0 1 4-4h14" />
                                            <path d="m7 22-4-4 4-4" />
                                            <path d="M21 13v1a4 4 0 0 1-4 4H3" />
                                        </svg>
                                        <span
                                            class="pointer-events-none absolute bottom-full right-0 z-30 mb-1 hidden whitespace-nowrap rounded bg-zinc-900 px-1.5 py-0.5 text-[11px] font-medium text-white shadow group-hover/tip:block group-focus-visible/tip:block dark:bg-zinc-100 dark:text-zinc-900"
                                            >{{ `Ambil alih dari ${takerLabel(task)}` }}</span
                                        >
                                    </button>
                                    <button
                                        type="button"
                                        class="group/tip relative inline-flex h-6 w-6 items-center justify-center rounded border"
                                        :class="taskActionClass.assign"
                                        aria-label="Tugaskan ke..."
                                        v-if="canAssign(task)"
                                        @click.stop="rowAction(task, 'assign')"
                                    >
                                        <svg
                                            class="h-3.5 w-3.5"
                                            viewBox="0 0 24 24"
                                            fill="none"
                                            stroke="currentColor"
                                            stroke-width="2"
                                            stroke-linecap="round"
                                            stroke-linejoin="round"
                                            aria-hidden="true"
                                        >
                                            <path d="M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2" />
                                            <circle cx="9" cy="7" r="4" />
                                            <path d="M19 8v6M22 11h-6" />
                                        </svg>
                                        <span
                                            class="pointer-events-none absolute bottom-full right-0 z-30 mb-1 hidden whitespace-nowrap rounded bg-zinc-900 px-1.5 py-0.5 text-[11px] font-medium text-white shadow group-hover/tip:block group-focus-visible/tip:block dark:bg-zinc-100 dark:text-zinc-900"
                                            >Tugaskan ke...</span
                                        >
                                    </button>
                                    <button
                                        type="button"
                                        class="group/tip relative inline-flex h-6 w-6 items-center justify-center rounded border"
                                        :class="taskActionClass.devDone"
                                        aria-label="Dev Done"
                                        v-if="canDevDone(task)"
                                        @click.stop="rowAction(task, 'dev_done')"
                                    >
                                        <svg
                                            class="h-3.5 w-3.5"
                                            viewBox="0 0 24 24"
                                            fill="none"
                                            stroke="currentColor"
                                            stroke-width="2"
                                            stroke-linecap="round"
                                            stroke-linejoin="round"
                                            aria-hidden="true"
                                        >
                                            <path d="M20 6 9 17l-5-5" />
                                        </svg>
                                        <span
                                            class="pointer-events-none absolute bottom-full right-0 z-30 mb-1 hidden whitespace-nowrap rounded bg-zinc-900 px-1.5 py-0.5 text-[11px] font-medium text-white shadow group-hover/tip:block group-focus-visible/tip:block dark:bg-zinc-100 dark:text-zinc-900"
                                            >Dev Done</span
                                        >
                                    </button>
                                    <button
                                        type="button"
                                        class="group/tip relative inline-flex h-6 w-6 items-center justify-center rounded border"
                                        :class="taskActionClass.worklog"
                                        aria-label="Worklog"
                                        @click.stop="rowAction(task, 'worklog')"
                                    >
                                        <svg
                                            class="h-3.5 w-3.5"
                                            viewBox="0 0 24 24"
                                            fill="none"
                                            stroke="currentColor"
                                            stroke-width="2"
                                            stroke-linecap="round"
                                            stroke-linejoin="round"
                                            aria-hidden="true"
                                        >
                                            <circle cx="12" cy="12" r="9" />
                                            <path d="M12 7v5l3 2" />
                                        </svg>
                                        <span
                                            class="pointer-events-none absolute bottom-full right-0 z-30 mb-1 hidden whitespace-nowrap rounded bg-zinc-900 px-1.5 py-0.5 text-[11px] font-medium text-white shadow group-hover/tip:block group-focus-visible/tip:block dark:bg-zinc-100 dark:text-zinc-900"
                                            >Worklog</span
                                        >
                                    </button>
                                    <button
                                        type="button"
                                        class="group/tip relative inline-flex h-6 w-6 items-center justify-center rounded border"
                                        :class="taskActionClass.plan"
                                        aria-label="Tambah ke Plan"
                                        v-if="can_add_to_plan"
                                        @click.stop="rowAction(task, 'add_to_plan')"
                                    >
                                        <svg
                                            class="h-3.5 w-3.5"
                                            viewBox="0 0 24 24"
                                            fill="none"
                                            stroke="currentColor"
                                            stroke-width="2"
                                            stroke-linecap="round"
                                            stroke-linejoin="round"
                                            aria-hidden="true"
                                        >
                                            <rect x="3" y="4" width="18" height="18" rx="2" />
                                            <path d="M16 2v4M8 2v4M3 10h18M12 14v4M10 16h4" />
                                        </svg>
                                        <span
                                            class="pointer-events-none absolute bottom-full right-0 z-30 mb-1 hidden whitespace-nowrap rounded bg-zinc-900 px-1.5 py-0.5 text-[11px] font-medium text-white shadow group-hover/tip:block group-focus-visible/tip:block dark:bg-zinc-100 dark:text-zinc-900"
                                            >Tambah ke Plan</span
                                        >
                                    </button>
                                </div>
                            </td>
                        </tr>
                        <tr v-if="flatTaskTree.length === 0">
                            <td colspan="10" class="px-2 py-8 text-center text-sm text-zinc-500">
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
                        <p class="font-mono text-xs text-zinc-500">
                            {{ selectedTask.external_id }}
                        </p>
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

                <div class="mt-3 flex flex-wrap items-center gap-1.5">
                    <span
                        class="inline-flex items-center rounded-full px-2 py-0.5 text-[11px] font-medium"
                        :class="statusBadgeClass(selectedTask.status)"
                    >
                        {{ selectedTask.status }}
                    </span>
                    <span :class="[taskPillBase, taskPillClass.product]">{{ selectedTask.product_code }}</span>
                    <span v-if="selectedTask.module_code" :class="[taskPillBase, taskPillClass.module]">{{
                        selectedTask.module_code
                    }}</span>
                    <span v-if="selectedTask.type_code" :class="[taskPillBase, taskPillClass.type]">{{
                        selectedTask.type_code
                    }}</span>
                    <span v-if="selectedTask.severity_code" :class="[taskPillBase, taskPillClass.product]">{{
                        selectedTask.severity_code
                    }}</span>
                    <button
                        v-if="selectedTask.parent_external_id"
                        type="button"
                        class="font-mono text-xs text-indigo-600 hover:text-indigo-900 dark:text-indigo-400"
                        @click="openParent(selectedTask.parent_external_id)"
                    >
                        ↳ {{ selectedTask.parent_external_id }}
                    </button>
                </div>

                <div class="mt-3 flex flex-wrap items-center gap-x-4 gap-y-1.5">
                    <div class="flex items-center gap-1.5" title="Diambil">
                        <span class="text-[11px] text-zinc-500">Diambil</span>
                        <span
                            v-if="takenByName"
                            class="inline-flex items-center gap-1.5 rounded-full bg-zinc-100 py-0.5 pl-0.5 pr-2 text-xs font-medium text-zinc-800 dark:bg-zinc-800 dark:text-zinc-200"
                        >
                            <span
                                class="inline-flex h-5 w-5 items-center justify-center rounded-full bg-emerald-100 text-emerald-700 dark:bg-emerald-900/40 dark:text-emerald-300 text-[10px] font-semibold"
                                >{{ initials(takenByName) }}</span
                            >
                            {{ takenByName }}
                        </span>
                        <span v-else class="text-xs text-zinc-400 dark:text-zinc-500">Belum ada</span>
                    </div>
                    <div class="flex items-center gap-1.5" title="Pre-assigned">
                        <span class="text-[11px] text-zinc-500">Pre-assigned</span>
                        <span
                            v-if="preAssignedName"
                            class="inline-flex items-center gap-1.5 rounded-full bg-zinc-100 py-0.5 pl-0.5 pr-2 text-xs font-medium text-zinc-800 dark:bg-zinc-800 dark:text-zinc-200"
                        >
                            <span
                                class="inline-flex h-5 w-5 items-center justify-center rounded-full bg-amber-100 text-amber-700 dark:bg-amber-900/40 dark:text-amber-300 text-[10px] font-semibold"
                                >{{ initials(preAssignedName) }}</span
                            >
                            {{ preAssignedName }}
                        </span>
                        <span v-else class="text-xs text-zinc-400 dark:text-zinc-500">Belum ada</span>
                    </div>
                </div>

                <!-- Actions -->
                <div class="mt-4 border-t border-zinc-200 pt-3 dark:border-zinc-800">
                    <div class="flex flex-wrap items-center gap-1.5">
                        <button
                            type="button"
                            :class="[actionButtonBase, taskActionClass.take]"
                            v-if="canTake(selectedTask)"
                            @click="handleTaskAction(selectedTask, 'take')"
                        >
                            <svg
                                class="h-3.5 w-3.5"
                                viewBox="0 0 24 24"
                                fill="none"
                                stroke="currentColor"
                                stroke-width="2"
                                stroke-linecap="round"
                                stroke-linejoin="round"
                                aria-hidden="true"
                            >
                                <path d="M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2" />
                                <circle cx="9" cy="7" r="4" />
                                <path d="M19 8v6M22 11h-6" />
                            </svg>
                            Ambil
                        </button>
                        <button
                            type="button"
                            :class="[actionButtonBase, taskActionClass.takeover]"
                            v-if="canTakeOver(selectedTask)"
                            @click="handleTaskAction(selectedTask, 'takeover')"
                        >
                            <svg
                                class="h-3.5 w-3.5"
                                viewBox="0 0 24 24"
                                fill="none"
                                stroke="currentColor"
                                stroke-width="2"
                                stroke-linecap="round"
                                stroke-linejoin="round"
                                aria-hidden="true"
                            >
                                <path d="m17 2 4 4-4 4" />
                                <path d="M3 11v-1a4 4 0 0 1 4-4h14" />
                                <path d="m7 22-4-4 4-4" />
                                <path d="M21 13v1a4 4 0 0 1-4 4H3" />
                            </svg>
                            Ambil alih dari {{ takerLabel(selectedTask) }}
                        </button>
                        <button
                            type="button"
                            :class="[actionButtonBase, taskActionClass.assign]"
                            v-if="canAssign(selectedTask)"
                            @click="rowAction(selectedTask, 'assign')"
                        >
                            <svg
                                class="h-3.5 w-3.5"
                                viewBox="0 0 24 24"
                                fill="none"
                                stroke="currentColor"
                                stroke-width="2"
                                stroke-linecap="round"
                                stroke-linejoin="round"
                                aria-hidden="true"
                            >
                                <path d="M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2" />
                                <circle cx="9" cy="7" r="4" />
                                <path d="M19 8v6M22 11h-6" />
                            </svg>
                            Tugaskan
                        </button>
                        <button
                            type="button"
                            :class="[actionButtonBase, taskActionClass.devDone]"
                            v-if="canDevDone(selectedTask)"
                            @click="handleTaskAction(selectedTask, 'dev_done')"
                        >
                            <svg
                                class="h-3.5 w-3.5"
                                viewBox="0 0 24 24"
                                fill="none"
                                stroke="currentColor"
                                stroke-width="2"
                                stroke-linecap="round"
                                stroke-linejoin="round"
                                aria-hidden="true"
                            >
                                <path d="M20 6 9 17l-5-5" />
                            </svg>
                            Dev Done
                        </button>
                        <button
                            type="button"
                            :class="[actionButtonBase, taskActionClass.worklog]"
                            @click="handleTaskAction(selectedTask, 'worklog')"
                        >
                            <svg
                                class="h-3.5 w-3.5"
                                viewBox="0 0 24 24"
                                fill="none"
                                stroke="currentColor"
                                stroke-width="2"
                                stroke-linecap="round"
                                stroke-linejoin="round"
                                aria-hidden="true"
                            >
                                <circle cx="12" cy="12" r="9" />
                                <path d="M12 7v5l3 2" />
                            </svg>
                            Worklog
                        </button>
                        <button
                            type="button"
                            :class="[actionButtonBase, taskActionClass.plan]"
                            v-if="can_add_to_plan"
                            @click="handleTaskAction(selectedTask, 'add_to_plan')"
                        >
                            <svg
                                class="h-3.5 w-3.5"
                                viewBox="0 0 24 24"
                                fill="none"
                                stroke="currentColor"
                                stroke-width="2"
                                stroke-linecap="round"
                                stroke-linejoin="round"
                                aria-hidden="true"
                            >
                                <rect x="3" y="4" width="18" height="18" rx="2" />
                                <path d="M16 2v4M8 2v4M3 10h18M12 14v4M10 16h4" />
                            </svg>
                            Tambah ke Plan
                        </button>
                        <a
                            :href="`https://taskmanager.apps.sismedika.com/tasks/${encodeURIComponent(selectedTask.external_id)}`"
                            target="_blank"
                            rel="noopener noreferrer"
                            :class="[
                                actionButtonBase,
                                'border-zinc-300 bg-white text-zinc-700 hover:bg-zinc-50 dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-300 dark:hover:bg-zinc-800',
                            ]"
                        >
                            Buka di TaskManager
                        </a>
                    </div>

                    <div
                        v-if="canAssign(selectedTask)"
                        class="mt-3 rounded-md border border-indigo-200 bg-indigo-50/50 p-3 dark:border-indigo-900 dark:bg-indigo-950/30"
                        :class="showAssign ? 'ring-2 ring-indigo-400' : ''"
                    >
                        <label for="assign-employee" class="text-xs font-medium text-indigo-700 dark:text-indigo-300">
                            Tugaskan ke developer
                        </label>
                        <div class="mt-1 flex items-center gap-2">
                            <select
                                id="assign-employee"
                                ref="assignSelect"
                                v-model.number="assignTargetId"
                                class="min-w-0 flex-1 rounded-md border border-zinc-300 bg-white px-2 py-1.5 text-sm text-zinc-900 dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-100"
                            >
                                <option :value="null" disabled>Pilih developer</option>
                                <option v-for="employee in employees" :key="employee.id" :value="employee.id">
                                    {{ employee.name }}
                                </option>
                            </select>
                            <button
                                type="button"
                                class="inline-flex items-center gap-1.5 rounded-md border border-indigo-300 bg-indigo-50 px-3 py-1.5 text-sm font-medium text-indigo-700 hover:bg-indigo-100 disabled:cursor-not-allowed disabled:opacity-50 dark:border-indigo-800 dark:bg-indigo-950 dark:text-indigo-300 dark:hover:bg-indigo-900"
                                :disabled="assignTargetId === null"
                                @click="submitAssign(selectedTask)"
                            >
                                Tugaskan
                            </button>
                        </div>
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
                        :current-employee-id="props.auth?.id ?? undefined"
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
                        v-else-if="detailStale"
                        class="rounded-md bg-amber-50 p-3 text-amber-800 dark:bg-amber-900/30 dark:text-amber-400"
                    >
                        {{ detailStale }}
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
                            <p class="whitespace-pre-wrap text-zinc-700 dark:text-zinc-300">
                                <template v-for="(seg, i) in linkify(detail.description)" :key="i">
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

                        <div v-if="detail.notes" class="space-y-1">
                            <h5 class="font-medium text-zinc-700 dark:text-zinc-300">Catatan</h5>
                            <p class="whitespace-pre-wrap text-zinc-700 dark:text-zinc-300">
                                {{ detail.notes }}
                            </p>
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
                                <dd class="mt-0.5 text-zinc-900 dark:text-zinc-100">
                                    {{ detail.iteration_count }}
                                </dd>
                            </div>
                            <div>
                                <dt class="text-xs text-zinc-500">Diskusi</dt>
                                <dd class="mt-0.5 text-zinc-900 dark:text-zinc-100">
                                    {{ detail.discussion_count }}
                                </dd>
                            </div>
                            <div v-if="detail.release_status">
                                <dt class="text-xs text-zinc-500">Status Rilis</dt>
                                <dd class="mt-0.5 text-zinc-900 dark:text-zinc-100">
                                    {{ detail.release_status }}
                                </dd>
                            </div>
                            <div v-if="detail.on_hold_reason">
                                <dt class="text-xs text-zinc-500">Alasan Hold</dt>
                                <dd class="mt-0.5 text-zinc-900 dark:text-zinc-100">
                                    {{ detail.on_hold_reason }}
                                </dd>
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

                        <div class="space-y-2">
                            <h5 class="font-medium text-zinc-700 dark:text-zinc-300">Komentar</h5>
                            <p v-if="discussion.length === 0" class="text-zinc-500 text-sm">
                                <template v-if="detail.discussion_count > 0">
                                    {{ detail.discussion_count }} pesan diskusi tidak dapat dimuat dari TaskManager.
                                </template>
                                <template v-else>Belum ada diskusi.</template>
                            </p>
                            <div v-else class="space-y-2">
                                <div
                                    v-for="msg in discussion"
                                    :key="msg.id"
                                    class="p-2 rounded bg-zinc-50 dark:bg-zinc-800/50 border border-zinc-200 dark:border-zinc-700"
                                >
                                    <div class="flex items-center justify-between gap-2 mb-1">
                                        <span class="font-medium text-sm text-zinc-900 dark:text-zinc-100">{{
                                            msg.author
                                        }}</span>
                                        <span class="text-xs text-zinc-500 whitespace-nowrap">{{
                                            formatDateTime(msg.created_at)
                                        }}</span>
                                    </div>
                                    <p class="whitespace-pre-wrap text-sm text-zinc-700 dark:text-zinc-300">
                                        {{ msg.text }}
                                    </p>
                                </div>
                            </div>
                        </div>
                    </template>

                    <!-- Dates -->
                    <dl v-if="dateRows.length" class="grid grid-cols-2 gap-x-3 gap-y-2 text-xs">
                        <div v-for="row in dateRows" :key="row.label">
                            <dt class="text-zinc-500">{{ row.label }}</dt>
                            <dd class="mt-0.5 text-zinc-900 dark:text-zinc-100">
                                {{ row.value }}
                            </dd>
                        </div>
                    </dl>

                    <template v-if="detail">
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
                    </template>

                    <!-- Local assignment history -->
                    <section class="space-y-1 text-sm" aria-label="Riwayat assignee">
                        <h5 class="font-medium text-zinc-700 dark:text-zinc-300">Riwayat assignee</h5>
                        <p v-if="assignmentEvents.length === 0" class="text-zinc-500">
                            Belum ada perubahan terdeteksi.
                        </p>
                        <ol v-else class="space-y-1.5 border-l border-zinc-200 pl-3 dark:border-zinc-700">
                            <li v-for="(event, index) in assignmentEvents" :key="`${event.detected_at}-${index}`">
                                <p class="text-zinc-900 dark:text-zinc-100">
                                    {{ eventLabel(event) }}
                                </p>
                                <p class="text-xs text-zinc-500">terdeteksi {{ formatDateTime(event.detected_at) }}</p>
                            </li>
                        </ol>
                        <p class="text-xs text-zinc-500">
                            Waktu adalah saat perubahan terdeteksi aplikasi ini, bukan waktu pasti di TaskManager.
                        </p>
                    </section>
                </div>
            </aside>
        </div>
    </div>
</template>
