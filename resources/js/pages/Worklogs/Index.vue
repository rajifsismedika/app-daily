<script setup lang="ts">
import { computed, reactive } from 'vue';
import { router, usePage } from '@inertiajs/vue3';

import ScopeToggle from '@/components/ui/ScopeToggle.vue';

import {
    canResend,
    hoursText,
    needsDecision,
    worklogStatusClass,
    worklogStatusLabel,
    type WorklogEntryRow,
} from '@/components/worklogs/worklog';
import SelectMenu from '@/components/ui/SelectMenu.vue';

interface EmployeeOption {
    id: number;
    name: string;
}

const props = defineProps<{
    scope: string;
    team_size: number;
    entries: WorklogEntryRow[];
    employee_id: number;
    can_view_team: boolean;
    employees: EmployeeOption[];
    status_filter: string;
    session_ready: boolean;
    statuses: string[];
}>();

const page = usePage();
const viewerId = computed(() => page.props.auth?.id);

const errors = reactive<Record<string, string[]>>({});

// Only the owner can edit, and only while the entry is still queued (not yet sent to TaskMgr).
function canEdit(entry: WorklogEntryRow): boolean {
    return entry.employee_id === viewerId.value;
}

const canFlush = computed(() => props.session_ready && props.entries.some((entry) => entry.status === 'queued'));

function employeeName(id: number): string {
    return props.employees.find((employee) => employee.id === id)?.name ?? `#${id}`;
}

function visit(overrides: Record<string, string>) {
    router.get(
        '/worklogs',
        {
            ...(props.status_filter ? { status: props.status_filter } : {}),
            ...(props.scope === 'all' ? { scope: 'all' } : {}),
            ...(props.can_view_team ? { employee: String(props.employee_id) } : {}),
            ...overrides,
        },
        { preserveScroll: true, preserveState: false },
    );
}

function filterStatus(value: string) {
    visit({ status: value });
}

function filterEmployee(value: string) {
    visit({ employee: value });
}

function flush() {
    router.post('/worklogs/flush', {}, { preserveScroll: true });
}

function resolveEntry(entry: WorklogEntryRow, resolution: 'already_exists' | 'resend') {
    router.post(
        `/worklogs/${entry.id}/resolve`,
        { resolution },
        {
            preserveScroll: true,
            onError: (bag) => {
                for (const key of Object.keys(errors)) delete errors[key];
                Object.assign(errors, bag);
            },
        },
    );
}

const statusOptions = computed(() => [
    { value: '', label: 'Semua status' },
    ...props.statuses.map((status) => ({ value: status, label: worklogStatusLabel(status) })),
]);
const employeeOptions = computed(() =>
    props.employees.map((employee) => ({ value: String(employee.id), label: employee.name })),
);
</script>

<template>
    <div class="flex flex-col gap-4">
        <ScopeToggle v-if="can_view_team" :scope="scope" :team-size="team_size" />

        <div class="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
            <div>
                <h1 class="text-2xl font-semibold text-zinc-900 dark:text-zinc-100">Worklog</h1>
                <p class="text-sm text-zinc-500 dark:text-zinc-400">
                    {{ entries.length }} worklog terakhir · antrean tidak pernah kedaluwarsa
                </p>
            </div>

            <div class="flex flex-wrap items-center gap-2">
                <SelectMenu
                    :model-value="status_filter"
                    @update:model-value="filterStatus"
                    :options="statusOptions"
                    variant="filter"
                />

                <SelectMenu
                    v-if="can_view_team"
                    :model-value="String(employee_id)"
                    @update:model-value="filterEmployee"
                    :options="employeeOptions"
                    variant="filter"
                />

                <button
                    type="button"
                    class="ui-btn ui-btn-secondary"
                    :disabled="!canFlush"
                    :title="session_ready ? 'Kirim semua antrean' : 'Sesi TaskMgr kedaluwarsa — masuk ulang dulu'"
                    @click="flush"
                >
                    Kirim semua antrean
                </button>
            </div>
        </div>

        <p
            v-if="!session_ready"
            class="rounded-xl border border-amber-200 bg-amber-50 px-3 py-2 text-sm text-amber-800 dark:border-amber-900 dark:bg-amber-950 dark:text-amber-300"
        >
            Sesi TaskMgr tidak ada atau sudah kedaluwarsa. Antrean tetap tersimpan; masuk ulang untuk mengirimnya.
        </p>

        <p v-if="errors.resolution" class="text-sm text-red-600 dark:text-red-400">{{ errors.resolution[0] }}</p>

        <div class="ui-card overflow-hidden">
            <div class="overflow-x-auto">
                <table class="w-full text-sm">
                    <thead class="ui-thead">
                        <tr>
                            <th class="px-4 py-3">Tanggal</th>
                            <th class="px-4 py-3">Task</th>
                            <th v-if="can_view_team" class="px-4 py-3">Karyawan</th>
                            <th class="px-4 py-3">Jam</th>
                            <th class="px-4 py-3">Deskripsi</th>
                            <th class="px-4 py-3">Status</th>
                            <th class="px-4 py-3">Percobaan</th>
                            <th class="px-4 py-3">Aksi</th>
                        </tr>
                    </thead>
                    <tbody class="divide-y divide-zinc-100 dark:divide-zinc-800">
                        <tr v-for="entry in entries" :key="entry.id">
                            <td class="whitespace-nowrap px-4 py-3 text-zinc-600 dark:text-zinc-400">
                                {{ entry.work_date }}
                            </td>
                            <td class="max-w-xs px-4 py-3">
                                <div class="truncate text-zinc-900 dark:text-zinc-100" :title="entry.task_title ?? ''">
                                    {{ entry.task_title ?? '—' }}
                                </div>
                                <div class="font-mono text-[11px] text-zinc-500">
                                    {{ entry.task_external_id ?? '—' }}
                                </div>
                            </td>
                            <td
                                v-if="can_view_team"
                                class="whitespace-nowrap px-4 py-3 text-zinc-600 dark:text-zinc-400"
                            >
                                {{ employeeName(entry.employee_id) }}
                            </td>
                            <td class="whitespace-nowrap px-4 py-3 text-zinc-600 dark:text-zinc-400">
                                {{ hoursText(entry.hours) }}
                            </td>
                            <td class="max-w-sm px-4 py-3 text-zinc-700 dark:text-zinc-300" :title="entry.description">
                                <span class="line-clamp-2">{{ entry.description }}</span>
                            </td>
                            <td class="px-4 py-3">
                                <span
                                    class="inline-flex items-center rounded-full px-2 py-0.5 text-[11px] font-medium"
                                    :class="worklogStatusClass(entry.status)"
                                >
                                    {{ worklogStatusLabel(entry.status) }}
                                </span>
                                <p v-if="entry.last_error" class="mt-1 text-[11px] text-red-600 dark:text-red-400">
                                    {{ entry.last_error }}
                                </p>
                                <p v-if="entry.sent_at" class="mt-1 text-[11px] text-zinc-500">
                                    Terkirim {{ entry.sent_at }}
                                </p>
                            </td>
                            <td class="px-4 py-3 text-zinc-600 dark:text-zinc-400">{{ entry.attempts }}</td>
                            <td class="whitespace-nowrap px-4 py-3">
                                <div class="flex gap-1">
                                    <button
                                        v-if="needsDecision(entry.status)"
                                        type="button"
                                        class="ui-btn ui-btn-sm ui-btn-secondary"
                                        @click="resolveEntry(entry, 'already_exists')"
                                    >
                                        Sudah ada
                                    </button>
                                    <button
                                        v-if="canResend(entry.status)"
                                        type="button"
                                        class="ui-btn ui-btn-sm ui-btn-secondary"
                                        :disabled="entry.employee_id === viewerId && !session_ready"
                                        :title="
                                            entry.employee_id === viewerId
                                                ? undefined
                                                : 'Dikirim memakai sesi pemilik; bila sesinya tidak aktif, terkirim saat ia login berikutnya.'
                                        "
                                        @click="resolveEntry(entry, 'resend')"
                                    >
                                        Kirim ulang
                                    </button>
                                    <a
                                        v-if="canEdit(entry)"
                                        :href="`/worklogs/${entry.id}/edit`"
                                        class="ui-btn ui-btn-sm ui-btn-secondary"
                                    >
                                        Edit
                                    </a>
                                </div>
                            </td>
                        </tr>
                        <tr v-if="entries.length === 0">
                            <td :colspan="can_view_team ? 8 : 7" class="px-2 py-8 text-center text-sm text-zinc-500">
                                Belum ada worklog untuk filter ini.
                            </td>
                        </tr>
                    </tbody>
                </table>
            </div>
        </div>
    </div>
</template>
