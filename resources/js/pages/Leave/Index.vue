<script setup lang="ts">
import { Link, router } from '@inertiajs/vue3';

import { STATUS_LABELS, formatDate, statusBadgeClass } from '@/components/leave/leave';
import ScopeToggle from '@/components/ui/ScopeToggle.vue';

interface LeaveRow {
    id: number;
    employee_name: string;
    replacement_name: string;
    leave_type_label: string;
    start_date: string;
    end_date: string;
    total_days: number;
    status: string;
}

const props = defineProps<{
    leaves: LeaveRow[];
    statuses: string[];
    status_filter: string;
    is_lead: boolean;
    scope: string;
    team_size: number;
    has_profile: boolean;
}>();

function filterStatus(event: Event) {
    const status = (event.target as HTMLSelectElement).value;
    router.get(
        '/leave',
        { ...(status ? { status } : {}), ...(props.scope === 'all' ? { scope: 'all' } : {}) },
        { preserveState: false },
    );
}
</script>

<template>
    <div class="flex flex-col gap-4">
        <ScopeToggle v-if="is_lead" :scope="scope" :team-size="team_size" />

        <div class="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
            <div>
                <h1 class="text-2xl font-semibold text-zinc-900 dark:text-zinc-100">Cuti</h1>
                <p class="text-sm text-zinc-500 dark:text-zinc-400">{{ leaves.length }} pengajuan</p>
            </div>
            <div class="flex flex-wrap items-center gap-2">
                <select
                    :value="status_filter"
                    class="rounded border border-zinc-300 bg-white px-2 py-1.5 text-sm dark:border-zinc-700 dark:bg-zinc-900"
                    @change="filterStatus"
                >
                    <option value="">Semua status</option>
                    <option v-for="status in statuses" :key="status" :value="status">
                        {{ STATUS_LABELS[status] ?? status }}
                    </option>
                </select>
                <Link
                    href="/leave/new"
                    class="rounded-md bg-indigo-600 px-3 py-1.5 text-sm font-semibold text-white shadow-sm hover:bg-indigo-500"
                >
                    Ajukan Cuti
                </Link>
            </div>
        </div>

        <p v-if="!has_profile" class="text-sm text-amber-700 dark:text-amber-400">
            Profil formulir belum diisi. Isi sekali saat mengajukan cuti pertama, lalu dipakai ulang.
        </p>

        <div
            class="overflow-hidden rounded-lg border border-zinc-200 bg-white shadow-sm dark:border-zinc-800 dark:bg-zinc-900"
        >
            <div class="overflow-x-auto">
                <table class="w-full text-xs">
                    <thead class="bg-zinc-50 text-left font-medium uppercase tracking-wide text-zinc-500 dark:bg-zinc-800">
                        <tr>
                            <th class="px-2 py-1.5">Pemohon</th>
                            <th class="px-2 py-1.5">Jenis</th>
                            <th class="px-2 py-1.5">Tanggal</th>
                            <th class="px-2 py-1.5">Hari</th>
                            <th class="px-2 py-1.5">Pengganti</th>
                            <th class="px-2 py-1.5">Status</th>
                            <th class="px-2 py-1.5"></th>
                        </tr>
                    </thead>
                    <tbody class="divide-y divide-zinc-200 dark:divide-zinc-800">
                        <tr v-for="leave in leaves" :key="leave.id" class="hover:bg-zinc-50 dark:hover:bg-zinc-800/50">
                            <td class="px-2 py-1.5 font-medium text-zinc-900 dark:text-zinc-100">
                                {{ leave.employee_name }}
                            </td>
                            <td class="px-2 py-1.5 text-zinc-700 dark:text-zinc-300">{{ leave.leave_type_label }}</td>
                            <td class="whitespace-nowrap px-2 py-1.5 text-zinc-600 dark:text-zinc-400">
                                {{ formatDate(leave.start_date) }} – {{ formatDate(leave.end_date) }}
                            </td>
                            <td class="px-2 py-1.5 text-zinc-600 dark:text-zinc-400">{{ leave.total_days }}</td>
                            <td class="px-2 py-1.5 text-zinc-600 dark:text-zinc-400">{{ leave.replacement_name }}</td>
                            <td class="px-2 py-1.5">
                                <span :class="statusBadgeClass(leave.status)">
                                    {{ STATUS_LABELS[leave.status] ?? leave.status }}
                                </span>
                            </td>
                            <td class="whitespace-nowrap px-2 py-1.5 text-right">
                                <Link
                                    :href="`/leave/${leave.id}`"
                                    class="rounded border border-zinc-300 px-2 py-0.5 text-[11px] hover:bg-zinc-50 dark:border-zinc-700 dark:hover:bg-zinc-800"
                                >
                                    Detail
                                </Link>
                            </td>
                        </tr>
                        <tr v-if="leaves.length === 0">
                            <td colspan="7" class="px-2 py-8 text-center text-sm text-zinc-500">
                                Belum ada pengajuan cuti.
                            </td>
                        </tr>
                    </tbody>
                </table>
            </div>
        </div>
    </div>
</template>
