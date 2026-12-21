<script setup lang="ts">
import { computed, ref } from 'vue';
import { router } from '@inertiajs/vue3';

import ScopeToggle from '@/components/ui/ScopeToggle.vue';

interface PlanCounts {
    done: number;
    postponed: number;
    cancelled: number;
    carry_over: number;
    total: number;
}

interface Score {
    positive: number;
    total: number;
}

interface EmployeeSummary {
    employee_id: number;
    employee: string;
    plan: PlanCounts;
    worklog_hours: string;
    notes: Record<string, number>;
    assessments: Record<string, Score>;
}

interface ExportRow {
    id: number;
    period: string;
    format: string;
    created_by: string;
    created_at: string;
}

const props = defineProps<{
    scope: string;
    team_size: number;
    period: string;
    locked: boolean;
    summary: EmployeeSummary[];
    exports: ExportRow[];
    formats: string[];
}>();

const month = ref(props.period);
const errors = ref<string[]>([]);
const processing = ref(false);

const noteKinds = computed(() => Object.keys(props.summary[0]?.notes ?? {}));
const dimensions = computed(() => Object.keys(props.summary[0]?.assessments ?? {}));

function openMonth() {
    if (!/^\d{4}-\d{2}$/.test(month.value)) return;
    router.get(
        '/periods',
        { period: month.value, ...(props.scope === 'all' ? { scope: 'all' } : {}) },
        { preserveScroll: true, replace: true },
    );
}

function toggleLock() {
    if (processing.value) return;
    const url = props.locked ? '/periods/unlock' : '/periods/lock';
    const question = props.locked
        ? `Buka kunci periode ${props.period}?`
        : `Kunci periode ${props.period}? Tulisan untuk bulan ini akan ditolak.`;
    if (!window.confirm(question)) return;

    router.post(
        url,
        { period: props.period },
        {
            preserveScroll: true,
            onStart: () => {
                processing.value = true;
                errors.value = [];
            },
            onFinish: () => {
                processing.value = false;
            },
            onError: (bag) => {
                errors.value = Object.values(bag).flat() as string[];
            },
        },
    );
}

const cell = 'px-2 py-1 text-right tabular-nums';
const head = 'px-2 py-1 text-right font-medium';
</script>

<template>
    <div class="flex flex-col gap-4">
        <ScopeToggle :scope="scope" :team-size="team_size" />

        <div class="flex flex-wrap items-center justify-between gap-3">
            <div>
                <h1 class="text-2xl font-semibold text-zinc-900 dark:text-zinc-100">Periode</h1>
                <p class="text-sm text-zinc-500 dark:text-zinc-400">
                    Ringkasan bulanan per karyawan, ekspor, dan kunci periode.
                </p>
            </div>
            <div class="flex flex-wrap items-center gap-2">
                <input
                    v-model="month"
                    type="month"
                    class="rounded border border-zinc-300 px-2 py-1 text-sm dark:border-zinc-700 dark:bg-zinc-900"
                    @change="openMonth"
                />
                <span
                    v-if="locked"
                    class="rounded bg-amber-100 px-2 py-0.5 text-xs font-medium text-amber-800 dark:bg-amber-900 dark:text-amber-200"
                >
                    Terkunci
                </span>
                <span
                    v-else
                    class="rounded bg-emerald-100 px-2 py-0.5 text-xs font-medium text-emerald-800 dark:bg-emerald-900 dark:text-emerald-200"
                >
                    Terbuka
                </span>
                <button
                    type="button"
                    :disabled="processing"
                    class="rounded border border-zinc-300 px-3 py-1 text-sm hover:bg-zinc-100 disabled:opacity-50 dark:border-zinc-700 dark:hover:bg-zinc-800"
                    @click="toggleLock"
                >
                    {{ locked ? 'Buka kunci' : 'Kunci periode' }}
                </button>
                <a
                    v-for="format in formats"
                    :key="format"
                    :href="`/periods/export?period=${period}&format=${format}${scope === 'all' ? '&scope=all' : ''}`"
                    class="rounded bg-zinc-900 px-3 py-1 text-sm text-white hover:bg-zinc-700 dark:bg-zinc-100 dark:text-zinc-900"
                >
                    Download {{ format.toUpperCase() }}
                </a>
            </div>
        </div>

        <div
            v-if="errors.length > 0"
            class="rounded border border-red-200 bg-red-50 px-3 py-2 text-sm text-red-700 dark:border-red-900 dark:bg-red-950 dark:text-red-300"
        >
            <p v-for="message in errors" :key="message">{{ message }}</p>
        </div>

        <div class="overflow-x-auto rounded border border-zinc-200 dark:border-zinc-800">
            <table class="w-full text-sm">
                <thead class="bg-zinc-50 text-zinc-600 dark:bg-zinc-900 dark:text-zinc-400">
                    <tr>
                        <th class="px-2 py-1 text-left font-medium">Karyawan</th>
                        <th :class="head" title="Plan selesai">Selesai</th>
                        <th :class="head" title="Plan ditunda">Ditunda</th>
                        <th :class="head" title="Plan dibatalkan">Batal</th>
                        <th :class="head" title="Carry-over">C/O</th>
                        <th :class="head" title="Total plan">Plan</th>
                        <th :class="head">Jam</th>
                        <th
                            v-for="kind in noteKinds"
                            :key="kind"
                            :class="head"
                            :title="`Catatan terverifikasi: ${kind}`"
                        >
                            {{ kind.slice(0, 4) }}
                        </th>
                        <th
                            v-for="dimension in dimensions"
                            :key="dimension"
                            :class="head"
                            :title="`Penilaian ${dimension} (positif/total)`"
                        >
                            {{ dimension.slice(0, 4) }}
                        </th>
                    </tr>
                </thead>
                <tbody class="divide-y divide-zinc-100 dark:divide-zinc-800">
                    <tr v-for="row in summary" :key="row.employee_id">
                        <td class="px-2 py-1">{{ row.employee }}</td>
                        <td :class="cell">{{ row.plan.done }}</td>
                        <td :class="cell">{{ row.plan.postponed }}</td>
                        <td :class="cell">{{ row.plan.cancelled }}</td>
                        <td :class="cell">{{ row.plan.carry_over }}</td>
                        <td :class="cell">{{ row.plan.total }}</td>
                        <td :class="cell">{{ row.worklog_hours }}</td>
                        <td v-for="kind in noteKinds" :key="kind" :class="cell">{{ row.notes[kind] ?? 0 }}</td>
                        <td v-for="dimension in dimensions" :key="dimension" :class="cell">
                            {{ row.assessments[dimension]?.positive ?? 0 }}/{{ row.assessments[dimension]?.total ?? 0 }}
                        </td>
                    </tr>
                    <tr v-if="summary.length === 0">
                        <td
                            class="px-2 py-3 text-center text-zinc-500"
                            :colspan="7 + noteKinds.length + dimensions.length"
                        >
                            Belum ada karyawan.
                        </td>
                    </tr>
                </tbody>
            </table>
        </div>

        <section>
            <h2 class="text-sm font-semibold text-zinc-900 dark:text-zinc-100">Ekspor terakhir</h2>
            <ul class="mt-2 divide-y divide-zinc-100 text-sm dark:divide-zinc-800">
                <li v-for="run in exports" :key="run.id" class="flex gap-3 py-1">
                    <span class="tabular-nums">{{ run.period }}</span>
                    <span class="uppercase">{{ run.format }}</span>
                    <span class="text-zinc-500">{{ run.created_by }}</span>
                    <span class="text-zinc-500">{{ run.created_at }}</span>
                </li>
                <li v-if="exports.length === 0" class="py-1 text-zinc-500">Belum ada ekspor.</li>
            </ul>
        </section>
    </div>
</template>
