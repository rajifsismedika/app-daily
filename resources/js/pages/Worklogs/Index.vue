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
    return entry.status === 'queued' && entry.employee_id === viewerId.value;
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

function filterStatus(event: Event) {
    visit({ status: (event.target as HTMLSelectElement).value });
}

function filterEmployee(event: Event) {
    visit({ employee: (event.target as HTMLSelectElement).value });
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
                <select
                    :value="status_filter"
                    class="rounded border border-zinc-300 bg-white px-2 py-1.5 text-sm dark:border-zinc-700 dark:bg-zinc-900"
                    @change="filterStatus"
                >
                    <option value="">Semua status</option>
                    <option v-for="status in statuses" :key="status" :value="status">
                        {{ worklogStatusLabel(status) }}
                    </option>
                </select>

                <select
                    v-if="can_view_team"
                    :value="String(employee_id)"
                    class="rounded border border-zinc-300 bg-white px-2 py-1.5 text-sm dark:border-zinc-700 dark:bg-zinc-900"
                    @change="filterEmployee"
                >
                    <option v-for="employee in employees" :key="employee.id" :value="String(employee.id)">
                        {{ employee.name }}
                    </option>
                </select>

                <button
                    type="button"
                    class="rounded-md border border-zinc-300 bg-white px-3 py-1.5 text-sm font-medium text-zinc-700 hover:bg-zinc-50 disabled:cursor-not-allowed disabled:opacity-50 dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-300 dark:hover:bg-zinc-800"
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
            class="rounded border border-amber-200 bg-amber-50 px-3 py-2 text-sm text-amber-800 dark:border-amber-900 dark:bg-amber-950 dark:text-amber-300"
        >
            Sesi TaskMgr tidak ada atau sudah kedaluwarsa. Antrean tetap tersimpan; masuk ulang untuk mengirimnya.
        </p>

        <p v-if="errors.resolution" class="text-sm text-red-600 dark:text-red-400">{{ errors.resolution[0] }}</p>

        <div
            class="overflow-hidden rounded-lg border border-zinc-200 bg-white shadow-sm dark:border-zinc-800 dark:bg-zinc-900"
        >
            <div class="overflow-x-auto">
                <table class="w-full text-xs">
                    <thead
                        class="bg-zinc-50 text-left font-medium uppercase tracking-wide text-zinc-500 dark:bg-zinc-800"
                    >
                        <tr>
                            <th class="px-2 py-1.5">Tanggal</th>
                            <th class="px-2 py-1.5">Task</th>
                            <th v-if="can_view_team" class="px-2 py-1.5">Karyawan</th>
                            <th class="px-2 py-1.5">Jam</th>
                            <th class="px-2 py-1.5">Deskripsi</th>
                            <th class="px-2 py-1.5">Status</th>
                            <th class="px-2 py-1.5">Percobaan</th>
                            <th class="px-2 py-1.5">Aksi</th>
                        </tr>
                    </thead>
                    <tbody class="divide-y divide-zinc-200 dark:divide-zinc-800">
                        <tr v-for="entry in entries" :key="entry.id">
                            <td class="whitespace-nowrap px-2 py-1.5 text-zinc-600 dark:text-zinc-400">
                                {{ entry.work_date }}
                            </td>
                            <td class="max-w-xs px-2 py-1.5">
                                <div class="truncate text-zinc-900 dark:text-zinc-100" :title="entry.task_title ?? ''">
                                    {{ entry.task_title ?? '—' }}
                                </div>
                                <div class="font-mono text-[11px] text-zinc-500">
                                    {{ entry.task_external_id ?? '—' }}
                                </div>
                            </td>
                            <td
                                v-if="can_view_team"
                                class="whitespace-nowrap px-2 py-1.5 text-zinc-600 dark:text-zinc-400"
                            >
                                {{ employeeName(entry.employee_id) }}
                            </td>
                            <td class="whitespace-nowrap px-2 py-1.5 text-zinc-600 dark:text-zinc-400">
                                {{ hoursText(entry.hours) }}
                            </td>
                            <td
                                class="max-w-sm px-2 py-1.5 text-zinc-700 dark:text-zinc-300"
                                :title="entry.description"
                            >
                                <span class="line-clamp-2">{{ entry.description }}</span>
                            </td>
                            <td class="px-2 py-1.5">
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
                            <td class="px-2 py-1.5 text-zinc-600 dark:text-zinc-400">{{ entry.attempts }}</td>
                            <td class="whitespace-nowrap px-2 py-1.5">
                                <div class="flex gap-1">
                                    <button
                                        v-if="needsDecision(entry.status)"
                                        type="button"
                                        class="rounded border border-zinc-300 px-2 py-0.5 text-[11px] hover:bg-zinc-50 dark:border-zinc-700 dark:hover:bg-zinc-800"
                                        @click="resolveEntry(entry, 'already_exists')"
                                    >
                                        Sudah ada
                                    </button>
                                    <button
                                        v-if="canResend(entry.status)"
                                        type="button"
                                        class="rounded border border-zinc-300 px-2 py-0.5 text-[11px] hover:bg-zinc-50 disabled:cursor-not-allowed disabled:opacity-50 dark:border-zinc-700 dark:hover:bg-zinc-800"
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
                                        class="rounded border border-zinc-300 px-2 py-0.5 text-[11px] hover:bg-zinc-50 dark:border-zinc-700 dark:hover:bg-zinc-800"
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
