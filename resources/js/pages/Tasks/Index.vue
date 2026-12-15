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
    updated_at: string;
    blocked: boolean;
    parent_external_id: string | null;
    is_subtask: boolean;
}

interface Pagination {
    page: number;
    page_size: number;
    total: number;
    last_page: number;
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
    pagination: Pagination;
    filters: TaskFiltersEcho;
    options: TaskFilterOptions;
    task_actions: QueuedAction[];
    worklogs: WorklogEntryRow[];
    worklog_session: boolean;
}>();

const selectedTask = ref<TaskRow | null>(null);
const showWorklog = ref(false);
const showAddToPlan = ref(false);

// The server owns the filtering, so the bar edits a projection of the echoed filters and every
// change becomes a fresh visit to the list route.
const filterState = computed(() => stateFromEcho(props.filters));
const appliedQuery = computed(() => queryFromEcho(props.filters));

const pageNumbers = computed(() => {
    const { page, last_page } = props.pagination;
    const first = Math.max(1, Math.min(page - 2, last_page - 4));
    const last = Math.min(last_page, first + 4);

    return Array.from({ length: last - first + 1 }, (_, index) => first + index);
});

const rangeStart = computed(() =>
    props.pagination.total === 0 ? 0 : (props.pagination.page - 1) * props.pagination.page_size + 1,
);

const rangeEnd = computed(() => Math.min(props.pagination.page * props.pagination.page_size, props.pagination.total));

const exportUrl = computed(() => {
    const search = new URLSearchParams(appliedQuery.value).toString();

    return search ? `/tasks/export?${search}` : '/tasks/export';
});

function goToPage(page: number) {
    if (page < 1 || page > props.pagination.last_page || page === props.pagination.page) return;

    router.get('/tasks', { ...appliedQuery.value, page: String(page) }, { preserveState: true, preserveScroll: true });
}

function openTask(task: TaskRow) {
    selectedTask.value = task;
    showWorklog.value = false;
}

/** Open the detail drawer for a parent task if it is on the current page. */
function openParent(externalId: string | null | undefined) {
    if (!externalId) return;
    const parent = props.tasks.find((candidate) => candidate.external_id === externalId);
    if (parent) selectedTask.value = parent;
}

function closeTask() {
    selectedTask.value = null;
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
                    {{ rangeStart }}–{{ rangeEnd }} dari {{ pagination.total.toLocaleString('id-ID') }} task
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

        <TaskFilterBar :filters="filterState" :options="options" base-url="/tasks" />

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
                            v-for="task in tasks"
                            :key="task.id"
                            class="cursor-pointer hover:bg-zinc-50 dark:hover:bg-zinc-800/50"
                            @click="openTask(task)"
                        >
                            <td class="px-2 py-1.5">
                                <span
                                    class="inline-flex items-center rounded-full px-2 py-0.5 text-[11px] font-medium"
                                    :class="statusBadgeClass(task.status)"
                                >
                                    {{ task.status }}
                                </span>
                            </td>
                            <td class="px-2 py-1.5 font-mono text-zinc-700 dark:text-zinc-300">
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
                            >
                                <div>{{ task.title }}</div>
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
                            <td class="px-2 py-1.5 text-zinc-500">{{ formatDate(task.created_at) }}</td>
                            <td class="px-2 py-1.5 text-zinc-500">{{ formatDate(task.dev_done_at) }}</td>
                            <td class="px-2 py-1.5 text-zinc-500">{{ formatDate(task.qc_done_at) }}</td>
                        </tr>
                        <tr v-if="tasks.length === 0">
                            <td colspan="8" class="px-2 py-8 text-center text-sm text-zinc-500">
                                Tidak ada task yang cocok dengan filter.
                            </td>
                        </tr>
                    </tbody>
                </table>
            </div>
        </div>

        <div class="flex flex-wrap items-center justify-between gap-2 text-sm text-zinc-600 dark:text-zinc-400">
            <p>{{ rangeStart }}–{{ rangeEnd }} dari {{ pagination.total.toLocaleString('id-ID') }}</p>

            <div class="flex items-center gap-1">
                <button
                    type="button"
                    class="rounded border border-zinc-300 px-2 py-1 disabled:opacity-40 dark:border-zinc-700"
                    :disabled="pagination.page <= 1"
                    @click="goToPage(pagination.page - 1)"
                >
                    Sebelumnya
                </button>
                <button
                    v-for="page in pageNumbers"
                    :key="page"
                    type="button"
                    class="rounded border px-2 py-1"
                    :class="
                        page === pagination.page
                            ? 'border-zinc-900 bg-zinc-900 text-white dark:border-zinc-100 dark:bg-zinc-100 dark:text-zinc-900'
                            : 'border-zinc-300 dark:border-zinc-700'
                    "
                    @click="goToPage(page)"
                >
                    {{ page }}
                </button>
                <button
                    type="button"
                    class="rounded border border-zinc-300 px-2 py-1 disabled:opacity-40 dark:border-zinc-700"
                    :disabled="pagination.page >= pagination.last_page"
                    @click="goToPage(pagination.page + 1)"
                >
                    Berikutnya
                </button>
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
                            {{ formatDateTime(selectedTask.created_at) }}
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
