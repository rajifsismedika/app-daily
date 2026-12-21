<script setup lang="ts">
import { Link, usePage } from '@inertiajs/vue3';
import { computed } from 'vue';

import ScopeToggle from '@/components/ui/ScopeToggle.vue';

interface Upcoming {
    id: number;
    title: string;
    product_code: string;
    exec_date: string | null;
    status: string;
}

interface Attention {
    submitted_notes: number;
    needs_check_worklogs: number;
    period: string;
    period_locked: boolean;
    cutover_ready: number;
    cutover_total: number;
}

interface Dashboard {
    today: string;
    week: string;
    plan: { done: number; open: number; blocked: number; total: number };
    upcoming: Upcoming[];
    hours_week: string;
    hours_today: string;
    worklog_queue: { queued: number; failed: number; needs_check: number };
    notes: { draft: number; submitted: number; verified: number; rejected: number };
    attention: Attention | null;
}

const props = defineProps<{ dashboard: Dashboard; is_lead: boolean; scope: string; team_size: number }>();

const page = usePage();
const name = computed(() => page.props.auth?.name ?? '');

const dateFormat = new Intl.DateTimeFormat('id-ID', { dateStyle: 'full', timeZone: 'UTC' });
const shortFormat = new Intl.DateTimeFormat('id-ID', { day: 'numeric', month: 'short', timeZone: 'UTC' });

const todayLabel = computed(() => dateFormat.format(new Date(`${props.dashboard.today}T00:00:00Z`)));
const shortDate = (iso: string | null) => (iso ? shortFormat.format(new Date(`${iso}T00:00:00Z`)) : '—');

const statusLabels: Record<string, string> = {
    not_started: 'Belum mulai',
    in_progress: 'Jalan',
    blocked: 'Blocked',
};

const queueTotal = computed(() => {
    const queue = props.dashboard.worklog_queue;

    return queue.queued + queue.failed + queue.needs_check;
});

const stats = computed(() => [
    { label: 'Plan selesai', value: `${props.dashboard.plan.done}/${props.dashboard.plan.total}` },
    { label: 'Berjalan / buka', value: props.dashboard.plan.open },
    { label: 'Blocked', value: props.dashboard.plan.blocked },
    { label: 'Jam hari ini', value: props.dashboard.hours_today },
    { label: 'Jam minggu ini', value: props.dashboard.hours_week },
]);

const actions = [
    { label: 'Catat Worklog', href: '/worklogs' },
    { label: 'Plan minggu ini', href: '/plans' },
    { label: 'Catat Support', href: '/supports' },
    { label: 'Tulis Catatan', href: '/notes' },
];

const noteRows = computed(() => [
    { label: 'Draft', value: props.dashboard.notes.draft },
    { label: 'Diajukan', value: props.dashboard.notes.submitted },
    { label: 'Terverifikasi', value: props.dashboard.notes.verified },
    { label: 'Ditolak', value: props.dashboard.notes.rejected },
]);

const card = 'rounded border border-zinc-200 bg-white p-4 dark:border-zinc-800 dark:bg-zinc-900';
const linkClass = 'text-sm text-indigo-600 hover:underline dark:text-indigo-400';
</script>

<template>
    <div class="space-y-6">
        <div>
            <h1 class="text-2xl font-semibold text-zinc-900 dark:text-zinc-100">Halo, {{ name }}</h1>
            <p class="text-sm text-zinc-500 dark:text-zinc-400">{{ todayLabel }}</p>
        </div>

        <ScopeToggle v-if="is_lead" :scope="scope" :team-size="team_size" />

        <section class="grid grid-cols-2 gap-3 md:grid-cols-5" aria-label="Ringkasan">
            <div v-for="stat in stats" :key="stat.label" :class="card">
                <p class="text-xs text-zinc-500 dark:text-zinc-400">{{ stat.label }}</p>
                <p class="mt-1 text-2xl font-semibold text-zinc-900 tabular-nums dark:text-zinc-100">
                    {{ stat.value }}
                </p>
            </div>
        </section>

        <section class="flex flex-wrap gap-2" aria-label="Aksi cepat">
            <Link
                v-for="action in actions"
                :key="action.href"
                :href="action.href"
                class="rounded border border-zinc-300 bg-white px-3 py-1.5 text-sm text-zinc-800 hover:bg-zinc-50 dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-200 dark:hover:bg-zinc-800"
            >
                {{ action.label }}
            </Link>
        </section>

        <section
            v-if="dashboard.attention"
            class="rounded border border-amber-200 bg-amber-50 p-4 dark:border-amber-900 dark:bg-amber-950"
        >
            <h2 class="mb-3 text-sm font-semibold text-amber-900 dark:text-amber-200">Perlu tindakan</h2>
            <ul class="space-y-1.5 text-sm text-amber-900 dark:text-amber-200">
                <li class="flex items-center justify-between gap-3">
                    <span>Catatan menunggu verifikasi: <strong>{{ dashboard.attention.submitted_notes }}</strong></span>
                    <Link href="/notes?status=submitted" :class="linkClass">Buka</Link>
                </li>
                <li class="flex items-center justify-between gap-3">
                    <span>Worklog perlu dicek: <strong>{{ dashboard.attention.needs_check_worklogs }}</strong></span>
                    <Link href="/worklogs" :class="linkClass">Buka</Link>
                </li>
                <li class="flex items-center justify-between gap-3">
                    <span>
                        Periode {{ dashboard.attention.period }}:
                        <strong>{{ dashboard.attention.period_locked ? 'terkunci' : 'terbuka' }}</strong>
                    </span>
                    <Link href="/periods" :class="linkClass">Kelola</Link>
                </li>
                <li
                    v-if="dashboard.attention.cutover_ready < dashboard.attention.cutover_total"
                    class="flex items-center justify-between gap-3"
                >
                    <span>
                        Cutover: <strong>{{ dashboard.attention.cutover_ready }}</strong> dari
                        {{ dashboard.attention.cutover_total }} siap
                    </span>
                    <Link href="/cutover" :class="linkClass">Lihat</Link>
                </li>
            </ul>
        </section>

        <div class="grid gap-6 lg:grid-cols-2">
            <section :class="card">
                <div class="mb-3 flex items-center justify-between">
                    <h2 class="text-sm font-semibold text-zinc-900 dark:text-zinc-100">Plan belum selesai</h2>
                    <Link href="/plans" :class="linkClass">Semua</Link>
                </div>
                <p v-if="dashboard.upcoming.length === 0" class="text-sm text-zinc-500 dark:text-zinc-400">
                    Tidak ada plan yang tertunda minggu ini.
                </p>
                <table v-else class="w-full text-left text-sm">
                    <thead class="text-xs text-zinc-500 dark:text-zinc-400">
                        <tr>
                            <th class="pb-2 font-medium">Judul</th>
                            <th class="pb-2 font-medium">Produk</th>
                            <th class="pb-2 font-medium">Tgl</th>
                            <th class="pb-2 font-medium">Status</th>
                        </tr>
                    </thead>
                    <tbody class="text-zinc-800 dark:text-zinc-200">
                        <tr
                            v-for="item in dashboard.upcoming"
                            :key="item.id"
                            class="border-t border-zinc-100 dark:border-zinc-800"
                        >
                            <td class="max-w-48 truncate py-1.5 pr-2" :title="item.title">{{ item.title }}</td>
                            <td class="py-1.5 pr-2 whitespace-nowrap">{{ item.product_code }}</td>
                            <td class="py-1.5 pr-2 whitespace-nowrap">{{ shortDate(item.exec_date) }}</td>
                            <td class="py-1.5 whitespace-nowrap">{{ statusLabels[item.status] ?? item.status }}</td>
                        </tr>
                    </tbody>
                </table>
            </section>

            <div class="space-y-6">
                <section :class="card">
                    <div class="mb-3 flex items-center justify-between">
                        <h2 class="text-sm font-semibold text-zinc-900 dark:text-zinc-100">Antrean worklog</h2>
                        <Link v-if="queueTotal > 0" href="/worklogs" :class="linkClass">Buka worklog</Link>
                    </div>
                    <dl class="grid grid-cols-3 gap-2 text-center text-zinc-800 dark:text-zinc-200">
                        <div>
                            <dd class="text-xl font-semibold tabular-nums">{{ dashboard.worklog_queue.queued }}</dd>
                            <dt class="text-xs text-zinc-500 dark:text-zinc-400">Antre</dt>
                        </div>
                        <div>
                            <dd class="text-xl font-semibold tabular-nums">{{ dashboard.worklog_queue.failed }}</dd>
                            <dt class="text-xs text-zinc-500 dark:text-zinc-400">Gagal</dt>
                        </div>
                        <div>
                            <dd class="text-xl font-semibold tabular-nums">
                                {{ dashboard.worklog_queue.needs_check }}
                            </dd>
                            <dt class="text-xs text-zinc-500 dark:text-zinc-400">Perlu dicek</dt>
                        </div>
                    </dl>
                </section>

                <section :class="card">
                    <div class="mb-3 flex items-center justify-between">
                        <h2 class="text-sm font-semibold text-zinc-900 dark:text-zinc-100">Catatan saya</h2>
                        <Link href="/notes" :class="linkClass">Semua</Link>
                    </div>
                    <dl class="grid grid-cols-4 gap-2 text-center text-zinc-800 dark:text-zinc-200">
                        <div v-for="row in noteRows" :key="row.label">
                            <dd class="text-xl font-semibold tabular-nums">{{ row.value }}</dd>
                            <dt class="text-xs text-zinc-500 dark:text-zinc-400">{{ row.label }}</dt>
                        </div>
                    </dl>
                </section>
            </div>
        </div>
    </div>
</template>
