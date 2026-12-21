<script setup lang="ts">
import { computed, reactive, ref } from 'vue';
import { router } from '@inertiajs/vue3';

import ScopeToggle from '@/components/ui/ScopeToggle.vue';

interface AssessmentRow {
    id: number;
    employee_id: number;
    employee_name: string;
    period: string;
    dimension: string;
    positive_feedback: number;
    total_feedback: number;
    note: string | null;
    source: string | null;
    created_at: string;
}

interface EmployeeOption {
    id: number;
    name: string;
}

const props = defineProps<{
    scope: string;
    team_size: number;
    assessments: AssessmentRow[];
    total: number;
    page: number;
    page_size: number;
    period: string;
    employee_id: number;
    dimension: string;
    can_manage: boolean;
    employees: EmployeeOption[];
    periods: string[];
    dimensions: string[];
    sources: string[];
}>();

const errors = reactive<Record<string, string[]>>({});
const processing = ref(false);
const showModal = ref(false);
const editAssessment = ref<AssessmentRow | null>(null);

const form = reactive({
    employee_id: '',
    period: '',
    dimension: '',
    positive_feedback: '',
    total_feedback: '',
    note: '',
    source: 'manual',
});

function clearErrors() {
    for (const key of Object.keys(errors)) delete errors[key];
}

function openCreateModal() {
    clearErrors();
    form.employee_id = String(props.employee_id || props.assessments[0]?.employee_id || '');
    form.period = props.period;
    form.dimension = '';
    form.positive_feedback = '0';
    form.total_feedback = '0';
    form.note = '';
    form.source = 'manual';
    editAssessment.value = null;
    showModal.value = true;
}

function openEditModal(assessment: AssessmentRow) {
    clearErrors();
    form.employee_id = String(assessment.employee_id);
    form.period = assessment.period;
    form.dimension = assessment.dimension;
    form.positive_feedback = String(assessment.positive_feedback);
    form.total_feedback = String(assessment.total_feedback);
    form.note = assessment.note || '';
    form.source = assessment.source || 'manual';
    editAssessment.value = assessment;
    showModal.value = true;
}

function closeModal() {
    showModal.value = false;
    editAssessment.value = null;
}

function submit() {
    if (processing.value) return;

    router.post(
        '/assessments',
        {
            employee_id: Number(form.employee_id),
            period: form.period,
            dimension: form.dimension,
            positive_feedback: Number(form.positive_feedback),
            total_feedback: Number(form.total_feedback),
            note: form.note,
            source: form.source,
        },
        {
            preserveScroll: true,
            onStart: () => {
                processing.value = true;
            },
            onFinish: () => {
                processing.value = false;
            },
            onSuccess: () => {
                clearErrors();
                closeModal();
            },
            onError: (bag) => {
                clearErrors();
                Object.assign(errors, bag);
            },
        },
    );
}

function deleteAssessment(assessment: AssessmentRow) {
    if (
        !confirm(
            `Hapus penilaian ${assessment.employee_name} - ${dimensionLabel(assessment.dimension)} untuk ${assessment.period}?`,
        )
    )
        return;

    const params = new URLSearchParams({
        employee_id: String(assessment.employee_id),
        period: assessment.period,
        dimension: assessment.dimension,
    });

    router.delete(`/assessments?${params.toString()}`, { preserveScroll: true });
}

function dimensionLabel(dimension: string): string {
    const labels: Record<string, string> = {
        team_communication: 'Komunikasi Tim',
        stakeholder: 'Stakeholder',
    };
    return labels[dimension] ?? dimension;
}

function sourceLabel(source: string | null): string {
    if (!source) return '—';
    const labels: Record<string, string> = {
        manual: 'Manual',
        ai: 'AI',
    };
    return labels[source] ?? source;
}

function percentage(positive: number, total: number): string {
    if (total === 0) return '0%';
    return `${((positive / total) * 100).toFixed(1)}%`;
}

function formatPeriod(period: string): string {
    return period;
}

function visit(overrides: Record<string, string>) {
    router.get(
        '/assessments',
        {
            ...(props.period ? { period: props.period } : {}),
            ...(props.scope === 'all' ? { scope: 'all' } : {}),
            ...(props.can_manage ? { employee: String(props.employee_id) } : {}),
            ...(props.dimension ? { dimension: props.dimension } : {}),
            ...overrides,
        },
        { preserveScroll: true, preserveState: false },
    );
}

function filterPeriod(event: Event) {
    visit({ period: (event.target as HTMLSelectElement).value, page: '1' });
}

function filterEmployee(event: Event) {
    visit({ employee: (event.target as HTMLSelectElement).value, page: '1' });
}

function filterDimension(event: Event) {
    visit({ dimension: (event.target as HTMLSelectElement).value, page: '1' });
}

function changePage(page: number) {
    visit({ page: String(page) });
}

const totalPages = computed(() => Math.ceil(props.total / props.page_size) || 1);
</script>

<template>
    <div class="flex flex-col gap-4">
        <ScopeToggle v-if="can_manage" :scope="scope" :team-size="team_size" />

        <div class="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
            <div>
                <h1 class="text-2xl font-semibold text-zinc-900 dark:text-zinc-100">Penilaian Atasan</h1>
                <p class="text-sm text-zinc-500 dark:text-zinc-400">
                    {{ assessments.length }} dari {{ total }} penilaian
                </p>
            </div>

            <div class="flex flex-wrap items-center gap-2">
                <select
                    :value="period"
                    class="rounded border border-zinc-300 bg-white px-2 py-1.5 text-sm dark:border-zinc-700 dark:bg-zinc-900"
                    @change="filterPeriod"
                >
                    <option v-for="p in periods" :key="p" :value="p">{{ formatPeriod(p) }}</option>
                </select>

                <select
                    v-if="can_manage"
                    :value="String(employee_id)"
                    class="rounded border border-zinc-300 bg-white px-2 py-1.5 text-sm dark:border-zinc-700 dark:bg-zinc-900"
                    @change="filterEmployee"
                >
                    <option v-for="employee in employees" :key="employee.id" :value="String(employee.id)">
                        {{ employee.name }}
                    </option>
                </select>

                <select
                    :value="dimension"
                    class="rounded border border-zinc-300 bg-white px-2 py-1.5 text-sm dark:border-zinc-700 dark:bg-zinc-900"
                    @change="filterDimension"
                >
                    <option value="">Semua dimensi</option>
                    <option v-for="d in dimensions" :key="d" :value="d">{{ dimensionLabel(d) }}</option>
                </select>

                <button
                    v-if="can_manage"
                    type="button"
                    class="rounded-md bg-indigo-600 px-3 py-1.5 text-sm font-semibold text-white shadow-sm hover:bg-indigo-500"
                    @click="openCreateModal"
                >
                    Tambah Penilaian
                </button>
            </div>
        </div>

        <p v-for="(messages, field) in errors" :key="field" class="text-sm text-red-600 dark:text-red-400">
            {{ messages[0] }}
        </p>

        <div
            class="overflow-hidden rounded-lg border border-zinc-200 bg-white shadow-sm dark:border-zinc-800 dark:bg-zinc-900"
        >
            <div class="overflow-x-auto">
                <table class="w-full text-xs">
                    <thead
                        class="bg-zinc-50 text-left font-medium uppercase tracking-wide text-zinc-500 dark:bg-zinc-800"
                    >
                        <tr>
                            <th class="px-2 py-1.5">Periode</th>
                            <th class="px-2 py-1.5">Karyawan</th>
                            <th class="px-2 py-1.5">Dimensi</th>
                            <th class="px-2 py-1.5">Positif</th>
                            <th class="px-2 py-1.5">Total</th>
                            <th class="px-2 py-1.5">Persentase</th>
                            <th class="px-2 py-1.5">Sumber</th>
                            <th class="whitespace-nowrap px-2 py-1.5">Aksi</th>
                        </tr>
                    </thead>
                    <tbody class="divide-y divide-zinc-200 dark:divide-zinc-800">
                        <tr v-for="a in assessments" :key="a.id" class="hover:bg-zinc-50 dark:hover:bg-zinc-800/50">
                            <td class="whitespace-nowrap px-2 py-1.5 text-zinc-600 dark:text-zinc-400">
                                {{ formatPeriod(a.period) }}
                            </td>
                            <td class="px-2 py-1.5 font-medium text-zinc-900 dark:text-zinc-100">
                                {{ a.employee_name }}
                            </td>
                            <td class="px-2 py-1.5">
                                <span
                                    class="inline-flex items-center rounded-full px-1.5 py-0.5 text-[10px] font-medium bg-zinc-100 text-zinc-700 dark:bg-zinc-800 dark:text-zinc-300"
                                >
                                    {{ dimensionLabel(a.dimension) }}
                                </span>
                            </td>
                            <td class="whitespace-nowrap px-2 py-1.5 text-zinc-700 dark:text-zinc-300">
                                {{ a.positive_feedback }}
                            </td>
                            <td class="whitespace-nowrap px-2 py-1.5 text-zinc-700 dark:text-zinc-300">
                                {{ a.total_feedback }}
                            </td>
                            <td class="whitespace-nowrap px-2 py-1.5 font-medium text-zinc-900 dark:text-zinc-100">
                                {{ percentage(a.positive_feedback, a.total_feedback) }}
                            </td>
                            <td class="px-2 py-1.5">
                                <span
                                    class="inline-flex items-center rounded-full px-1.5 py-0.5 text-[10px] font-medium bg-purple-100 text-purple-800 dark:bg-purple-900/40 dark:text-purple-300"
                                >
                                    {{ sourceLabel(a.source) }}
                                </span>
                            </td>
                            <td class="whitespace-nowrap px-2 py-1.5 text-right">
                                <button
                                    v-if="can_manage"
                                    type="button"
                                    class="rounded border border-zinc-300 px-2 py-0.5 text-[11px] hover:bg-zinc-50 dark:border-zinc-700 dark:hover:bg-zinc-800 mr-1"
                                    @click="openEditModal(a)"
                                >
                                    Edit
                                </button>
                                <button
                                    v-if="can_manage"
                                    type="button"
                                    class="rounded border border-zinc-300 px-2 py-0.5 text-[11px] text-red-600 hover:bg-red-50 dark:border-zinc-700 dark:hover:bg-zinc-800"
                                    @click="deleteAssessment(a)"
                                >
                                    Hapus
                                </button>
                            </td>
                        </tr>
                        <tr v-if="assessments.length === 0">
                            <td colspan="8" class="px-2 py-8 text-center text-sm text-zinc-500">
                                Belum ada penilaian untuk filter ini.
                            </td>
                        </tr>
                    </tbody>
                </table>
            </div>

            <div
                v-if="totalPages > 1"
                class="border-t border-zinc-200 px-3 py-2 flex items-center justify-between dark:border-zinc-800"
            >
                <span class="text-xs text-zinc-500">
                    Halaman {{ page }} dari {{ totalPages }} ({{ total }} total)
                </span>
                <div class="flex gap-1">
                    <button
                        type="button"
                        :disabled="page === 1"
                        @click="changePage(page - 1)"
                        class="rounded border border-zinc-300 px-2 py-1 text-xs disabled:cursor-not-allowed disabled:opacity-50 dark:border-zinc-700"
                    >
                        Sebelumnya
                    </button>
                    <button
                        type="button"
                        :disabled="page === totalPages"
                        @click="changePage(page + 1)"
                        class="rounded border border-zinc-300 px-2 py-1 text-xs disabled:cursor-not-allowed disabled:opacity-50 dark:border-zinc-700"
                    >
                        Selanjutnya
                    </button>
                </div>
            </div>
        </div>

        <!-- Modal Create/Edit -->
        <Teleport to="body">
            <div v-if="showModal" class="fixed inset-0 z-50 overflow-y-auto">
                <div class="flex min-h-full items-center justify-center p-4">
                    <div class="fixed inset-0 bg-black/50 transition-opacity" @click="closeModal" />
                    <div class="relative w-full max-w-md rounded-lg bg-white shadow-xl dark:bg-zinc-900">
                        <div
                            class="flex items-center justify-between border-b border-zinc-200 px-4 py-3 dark:border-zinc-800"
                        >
                            <h2 class="text-lg font-semibold text-zinc-900 dark:text-zinc-100">
                                {{ editAssessment ? 'Edit Penilaian' : 'Tambah Penilaian' }}
                            </h2>
                            <button
                                type="button"
                                class="text-zinc-500 hover:text-zinc-900 dark:text-zinc-400 dark:hover:text-zinc-100"
                                @click="closeModal"
                            >
                                ✕
                            </button>
                        </div>

                        <form class="p-4 space-y-4" @submit.prevent="submit">
                            <p
                                v-for="(messages, field) in errors"
                                :key="field"
                                class="text-sm text-red-600 dark:text-red-400"
                            >
                                {{ messages[0] }}
                            </p>

                            <label class="flex flex-col gap-1 text-xs text-zinc-500 dark:text-zinc-400">
                                Karyawan <span class="text-red-500">*</span>
                                <select
                                    v-model="form.employee_id"
                                    required
                                    class="rounded border border-zinc-300 bg-white px-2 py-1.5 text-sm dark:border-zinc-700 dark:bg-zinc-800 dark:text-zinc-100"
                                >
                                    <option
                                        v-for="employee in employees"
                                        :key="employee.id"
                                        :value="String(employee.id)"
                                    >
                                        {{ employee.name }}
                                    </option>
                                </select>
                                <span v-if="errors.employee_id" class="text-red-600 dark:text-red-400">{{
                                    errors.employee_id[0]
                                }}</span>
                            </label>

                            <label class="flex flex-col gap-1 text-xs text-zinc-500 dark:text-zinc-400">
                                Periode <span class="text-red-500">*</span>
                                <input
                                    v-model="form.period"
                                    type="month"
                                    required
                                    class="rounded border border-zinc-300 bg-white px-2 py-1.5 text-sm dark:border-zinc-700 dark:bg-zinc-800 dark:text-zinc-100"
                                />
                                <span v-if="errors.period" class="text-red-600 dark:text-red-400">{{
                                    errors.period[0]
                                }}</span>
                            </label>

                            <label class="flex flex-col gap-1 text-xs text-zinc-500 dark:text-zinc-400">
                                Dimensi <span class="text-red-500">*</span>
                                <select
                                    v-model="form.dimension"
                                    required
                                    class="rounded border border-zinc-300 bg-white px-2 py-1.5 text-sm dark:border-zinc-700 dark:bg-zinc-800 dark:text-zinc-100"
                                >
                                    <option value="" disabled>Pilih dimensi</option>
                                    <option v-for="d in props.dimensions" :key="d" :value="d">
                                        {{ dimensionLabel(d) }}
                                    </option>
                                </select>
                                <span v-if="errors.dimension" class="text-red-600 dark:text-red-400">{{
                                    errors.dimension[0]
                                }}</span>
                            </label>

                            <div class="flex gap-2">
                                <label class="flex flex-1 flex-col gap-1 text-xs text-zinc-500 dark:text-zinc-400">
                                    Feedback Positif <span class="text-red-500">*</span>
                                    <input
                                        v-model="form.positive_feedback"
                                        type="number"
                                        min="0"
                                        required
                                        class="rounded border border-zinc-300 bg-white px-2 py-1.5 text-sm dark:border-zinc-700 dark:bg-zinc-800 dark:text-zinc-100"
                                    />
                                    <span v-if="errors.positive_feedback" class="text-red-600 dark:text-red-400">{{
                                        errors.positive_feedback[0]
                                    }}</span>
                                </label>

                                <label class="flex flex-col gap-1 text-xs text-zinc-500 dark:text-zinc-400">
                                    Total Feedback <span class="text-red-500">*</span>
                                    <input
                                        v-model="form.total_feedback"
                                        type="number"
                                        min="0"
                                        required
                                        class="rounded border border-zinc-300 bg-white px-2 py-1.5 text-sm dark:border-zinc-700 dark:bg-zinc-800 dark:text-zinc-100"
                                    />
                                    <span v-if="errors.total_feedback" class="text-red-600 dark:text-red-400">{{
                                        errors.total_feedback[0]
                                    }}</span>
                                </label>
                            </div>

                            <label class="flex flex-col gap-1 text-xs text-zinc-500 dark:text-zinc-400">
                                Sumber
                                <select
                                    v-model="form.source"
                                    class="rounded border border-zinc-300 bg-white px-2 py-1.5 text-sm dark:border-zinc-700 dark:bg-zinc-800 dark:text-zinc-100"
                                >
                                    <option v-for="s in props.sources" :key="s" :value="s">
                                        {{ sourceLabel(s) }}
                                    </option>
                                </select>
                            </label>

                            <label class="flex flex-col gap-1 text-xs text-zinc-500 dark:text-zinc-400">
                                Catatan (opsional)
                                <textarea
                                    v-model="form.note"
                                    rows="3"
                                    class="rounded border border-zinc-300 bg-white px-2 py-1.5 text-sm dark:border-zinc-700 dark:bg-zinc-800 dark:text-zinc-100"
                                    placeholder="Catatan tambahan..."
                                />
                            </label>

                            <div class="flex justify-end gap-2 pt-2 border-t border-zinc-200 dark:border-zinc-800">
                                <button
                                    type="button"
                                    class="rounded-md border border-zinc-300 bg-white px-3 py-1.5 text-sm font-medium text-zinc-700 hover:bg-zinc-50 dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-300 dark:hover:bg-zinc-800"
                                    @click="closeModal"
                                >
                                    Batal
                                </button>
                                <button
                                    type="submit"
                                    class="rounded-md bg-indigo-600 px-3 py-1.5 text-sm font-semibold text-white shadow-sm hover:bg-indigo-500 disabled:cursor-not-allowed disabled:opacity-50"
                                    :disabled="processing"
                                >
                                    {{ processing ? 'Menyimpan…' : 'Simpan' }}
                                </button>
                            </div>
                        </form>
                    </div>
                </div>
            </div>
        </Teleport>
    </div>
</template>
