<script setup lang="ts">
import { Link, router } from '@inertiajs/vue3';
import { computed, ref, watch } from 'vue';

import ConfirmDialog from '@/components/leave/ConfirmDialog.vue';
import LeaveTabs from '@/components/leave/LeaveTabs.vue';
import { STATUS_LABELS, formatRange, initials, statusBadgeClass } from '@/components/leave/leave';
import DateInput from '@/components/ui/DateInput.vue';
import ScopeToggle from '@/components/ui/ScopeToggle.vue';
import SelectMenu from '@/components/ui/SelectMenu.vue';

interface LeaveRow {
    id: number;
    employee_name: string;
    replacement_name: string;
    leave_type_label: string;
    start_date: string;
    end_date: string;
    total_days: number;
    status: string;
    can_delete: boolean;
}

const props = defineProps<{
    leaves: LeaveRow[];
    statuses: string[];
    status_filter: string;
    from: string;
    to: string;
    is_lead: boolean;
    scope: string;
    team_size: number;
    has_profile: boolean;
}>();

const status = ref(props.status_filter);
const from = ref(props.from);
const to = ref(props.to);
const filtered = computed(() => !!(status.value || from.value || to.value));

const statusOptions = computed(() => {
    // A bookmarked filter may name a status nobody has any more; keep it selectable.
    const codes =
        props.statuses.includes(status.value) || !status.value ? props.statuses : [...props.statuses, status.value];
    return [
        { code: '', label: 'Semua status' },
        ...codes.map((code) => ({ code, label: STATUS_LABELS[code] ?? code })),
    ];
});

// Keep the range in order: moving one end past the other drags the other along.
watch(from, (date) => {
    if (date && to.value && to.value < date) to.value = date;
});
watch(to, (date) => {
    if (date && from.value && from.value > date) from.value = date;
});
watch([status, from, to], () => {
    const query = { status: status.value, from: from.value, to: to.value, scope: props.scope === 'all' ? 'all' : '' };
    router.get('/leave', Object.fromEntries(Object.entries(query).filter(([, value]) => value)), {
        preserveState: true,
        preserveScroll: true,
        replace: true,
    });
});

function clearFilters() {
    status.value = from.value = to.value = '';
}

const target = ref<LeaveRow | null>(null);
const asking = ref(false);
const deleting = ref(false);

function ask(leave: LeaveRow) {
    target.value = leave;
    asking.value = true;
}

function remove() {
    if (!target.value || deleting.value) return;
    router.delete(`/leave/${target.value.id}`, {
        preserveScroll: true,
        onStart: () => (deleting.value = true),
        onFinish: () => {
            deleting.value = false;
            asking.value = false;
        },
    });
}

const filterLabel = 'mb-1.5 block text-sm font-medium text-zinc-700 dark:text-zinc-300';
// `neutral`, because app.css inverts every button whose class contains `bg-zinc-900` in dark mode.
const filterField =
    'h-11 w-full rounded-full border-0 bg-white px-4 text-sm text-zinc-900 shadow-sm focus:ring-2 focus:ring-indigo-600 focus:outline-none dark:bg-neutral-900 dark:text-zinc-100';
</script>

<template>
    <div class="flex flex-col gap-6">
        <ScopeToggle v-if="is_lead" :scope="scope" :team-size="team_size" />

        <div class="flex flex-col gap-4 sm:flex-row sm:items-end sm:justify-between">
            <div class="flex flex-col gap-3">
                <h1 class="text-2xl font-semibold text-zinc-900 dark:text-zinc-100">Cuti</h1>
                <LeaveTabs active="list" />
            </div>
            <Link
                href="/leave/new"
                class="inline-flex h-11 items-center rounded-full bg-indigo-600 px-5 text-sm font-semibold text-white shadow-sm transition-colors hover:bg-indigo-700 focus-visible:ring-2 focus-visible:ring-indigo-600 focus-visible:ring-offset-2 focus-visible:outline-none"
            >
                Ajukan Cuti
            </Link>
        </div>

        <div class="flex flex-wrap items-end gap-3" role="group" aria-label="Saring pengajuan">
            <div class="w-full sm:w-44">
                <label for="filter-from" :class="filterLabel">Dari tanggal</label>
                <DateInput id="filter-from" v-model="from" :class="filterField" />
            </div>
            <div class="w-full sm:w-44">
                <label for="filter-to" :class="filterLabel">Sampai tanggal</label>
                <DateInput id="filter-to" v-model="to" :class="filterField" />
            </div>
            <div class="w-full sm:w-56">
                <span :class="filterLabel">Status</span>
                <SelectMenu
                    v-model="status"
                    :aria-label="`Status: ${statusOptions.find((o) => o.code === status)?.label}`"
                    :options="statusOptions"
                    :class="filterField"
                />
            </div>
            <button
                v-if="filtered"
                type="button"
                class="h-11 rounded-full px-4 text-sm font-medium text-zinc-700 transition-colors hover:bg-zinc-200/70 focus-visible:ring-2 focus-visible:ring-indigo-600 focus-visible:outline-none dark:hover:bg-zinc-800"
                @click="clearFilters"
            >
                Hapus filter
            </button>
        </div>

        <p v-if="!has_profile" class="text-sm text-amber-700 dark:text-amber-400">
            Data diri belum diisi. Isi sekali saat mengajukan cuti pertama, lalu dipakai ulang.
        </p>

        <ul v-if="leaves.length" class="overflow-hidden rounded-3xl bg-white p-2 shadow-sm dark:bg-zinc-900">
            <li
                v-for="leave in leaves"
                :key="leave.id"
                class="flex items-center gap-2 rounded-2xl transition-colors hover:bg-zinc-50 dark:hover:bg-zinc-800/60"
            >
                <Link
                    :href="`/leave/${leave.id}`"
                    class="flex min-w-0 flex-1 items-center gap-4 rounded-2xl p-3 focus-visible:ring-2 focus-visible:ring-indigo-600 focus-visible:outline-none"
                >
                    <span
                        class="hidden h-10 w-10 shrink-0 items-center justify-center rounded-full bg-indigo-50 text-xs font-semibold text-indigo-700 sm:flex dark:bg-indigo-950 dark:text-indigo-300"
                        aria-hidden="true"
                    >
                        {{ initials(leave.employee_name) }}
                    </span>
                    <span
                        class="grid min-w-0 flex-1 gap-x-4 gap-y-1 text-sm sm:grid-cols-[minmax(0,1.2fr)_minmax(0,1.4fr)_10rem] sm:items-center"
                    >
                        <span class="min-w-0">
                            <span class="block truncate font-medium text-zinc-900 dark:text-zinc-100">
                                {{ leave.employee_name }}
                            </span>
                            <span class="block text-zinc-500">{{ leave.leave_type_label }}</span>
                        </span>
                        <span class="min-w-0">
                            <span class="block text-zinc-800 tabular-nums dark:text-zinc-200">
                                {{ formatRange(leave.start_date, leave.end_date) }}
                            </span>
                            <span class="block truncate text-zinc-500">
                                {{ leave.total_days }} hari kerja · Pengganti: {{ leave.replacement_name }}
                            </span>
                        </span>
                        <span>
                            <span :class="statusBadgeClass(leave.status)">
                                {{ STATUS_LABELS[leave.status] ?? leave.status }}
                            </span>
                        </span>
                    </span>
                </Link>
                <button
                    v-if="leave.can_delete"
                    type="button"
                    :aria-label="`Hapus cuti ${formatRange(leave.start_date, leave.end_date)}`"
                    class="mr-1 flex h-11 w-11 shrink-0 items-center justify-center rounded-full text-zinc-500 transition-colors hover:bg-red-50 hover:text-red-700 focus-visible:ring-2 focus-visible:ring-red-600 focus-visible:outline-none dark:hover:bg-red-950 dark:hover:text-red-300"
                    @click="ask(leave)"
                >
                    <svg viewBox="0 0 24 24" class="h-5 w-5" fill="none" stroke="currentColor" stroke-width="1.75">
                        <path
                            d="M4 7h16M10 11v6M14 11v6M6 7l1 13h10l1-13M9 7V4h6v3"
                            stroke-linecap="round"
                            stroke-linejoin="round"
                        />
                    </svg>
                </button>
                <span v-else class="mr-1 w-11 shrink-0" />
            </li>
        </ul>
        <p v-else class="rounded-3xl bg-white p-10 text-center text-sm text-zinc-500 shadow-sm dark:bg-zinc-900">
            {{ filtered ? 'Tidak ada cuti yang cocok dengan filter.' : 'Belum ada pengajuan cuti.' }}
        </p>

        <ConfirmDialog
            :open="asking"
            title="Hapus pengajuan cuti?"
            confirm-label="Hapus"
            busy-label="Menghapus…"
            :busy="deleting"
            danger
            @confirm="remove"
            @close="asking = false"
        >
            <template v-if="target">
                Cuti {{ formatRange(target.start_date, target.end_date) }} dihapus permanen. Kalau sudah dikirim,
                dokumennya di Documenso ikut dihapus dan tidak bisa ditandatangani lagi.
            </template>
        </ConfirmDialog>
    </div>
</template>
