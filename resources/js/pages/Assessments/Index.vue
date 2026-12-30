<script setup lang="ts">
import { computed, reactive, ref } from 'vue';
import { router } from '@inertiajs/vue3';

import ScopeToggle from '@/components/ui/ScopeToggle.vue';
import SelectMenu from '@/components/ui/SelectMenu.vue';
import BaseDialog from '@/components/ui/BaseDialog.vue';
import FormField from '@/components/ui/FormField.vue';
import BaseInput from '@/components/ui/BaseInput.vue';
import BaseTextarea from '@/components/ui/BaseTextarea.vue';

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

function filterPeriod(value: string) {
    visit({ period: value, page: '1' });
}

function filterEmployee(value: string) {
    visit({ employee: value, page: '1' });
}

function filterDimension(value: string) {
    visit({ dimension: value, page: '1' });
}

function changePage(page: number) {
    visit({ page: String(page) });
}

const totalPages = computed(() => Math.ceil(props.total / props.page_size) || 1);

const employeeOptions = computed(() =>
    props.employees.map((employee) => ({ value: String(employee.id), label: employee.name })),
);
const periodOptions = computed(() => props.periods.map((period) => ({ value: period, label: formatPeriod(period) })));
const dimensionOptions = computed(() =>
    props.dimensions.map((dimension) => ({ value: dimension, label: dimensionLabel(dimension) })),
);
const dimensionFilterOptions = computed(() => [{ value: '', label: 'Semua dimensi' }, ...dimensionOptions.value]);
const sourceOptions = computed(() => props.sources.map((source) => ({ value: source, label: sourceLabel(source) })));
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
                <SelectMenu
                    :model-value="period"
                    @update:model-value="filterPeriod"
                    :options="periodOptions"
                    variant="filter"
                />

                <SelectMenu
                    v-if="can_manage"
                    :model-value="String(employee_id)"
                    @update:model-value="filterEmployee"
                    :options="employeeOptions"
                    variant="filter"
                />

                <SelectMenu
                    :model-value="dimension"
                    @update:model-value="filterDimension"
                    :options="dimensionFilterOptions"
                    variant="filter"
                />

                <button v-if="can_manage" type="button" class="ui-btn ui-btn-primary" @click="openCreateModal">
                    Tambah Penilaian
                </button>
            </div>
        </div>

        <p v-for="(messages, field) in errors" :key="field" class="text-sm text-red-600 dark:text-red-400">
            {{ messages[0] }}
        </p>

        <div class="ui-card overflow-hidden">
            <div class="overflow-x-auto">
                <table class="w-full text-sm">
                    <thead class="ui-thead">
                        <tr>
                            <th class="px-4 py-3">Periode</th>
                            <th class="px-4 py-3">Karyawan</th>
                            <th class="px-4 py-3">Dimensi</th>
                            <th class="px-4 py-3">Positif</th>
                            <th class="px-4 py-3">Total</th>
                            <th class="px-4 py-3">Persentase</th>
                            <th class="px-4 py-3">Sumber</th>
                            <th class="whitespace-nowrap px-4 py-3">Aksi</th>
                        </tr>
                    </thead>
                    <tbody class="divide-y divide-zinc-100 dark:divide-zinc-800">
                        <tr v-for="a in assessments" :key="a.id" class="hover:bg-zinc-50 dark:hover:bg-zinc-800/50">
                            <td class="whitespace-nowrap px-4 py-3 text-zinc-600 dark:text-zinc-400">
                                {{ formatPeriod(a.period) }}
                            </td>
                            <td class="px-4 py-3 font-medium text-zinc-900 dark:text-zinc-100">
                                {{ a.employee_name }}
                            </td>
                            <td class="px-4 py-3">
                                <span
                                    class="inline-flex items-center rounded-full px-1.5 py-0.5 text-[10px] font-medium bg-zinc-100 text-zinc-700 dark:bg-zinc-800 dark:text-zinc-300"
                                >
                                    {{ dimensionLabel(a.dimension) }}
                                </span>
                            </td>
                            <td class="whitespace-nowrap px-4 py-3 text-zinc-700 dark:text-zinc-300">
                                {{ a.positive_feedback }}
                            </td>
                            <td class="whitespace-nowrap px-4 py-3 text-zinc-700 dark:text-zinc-300">
                                {{ a.total_feedback }}
                            </td>
                            <td class="whitespace-nowrap px-4 py-3 font-medium text-zinc-900 dark:text-zinc-100">
                                {{ percentage(a.positive_feedback, a.total_feedback) }}
                            </td>
                            <td class="px-4 py-3">
                                <span
                                    class="inline-flex items-center rounded-full px-1.5 py-0.5 text-[10px] font-medium bg-purple-100 text-purple-800 dark:bg-purple-900/40 dark:text-purple-300"
                                >
                                    {{ sourceLabel(a.source) }}
                                </span>
                            </td>
                            <td class="whitespace-nowrap px-4 py-3 text-right">
                                <button
                                    v-if="can_manage"
                                    type="button"
                                    class="ui-btn ui-btn-sm ui-btn-secondary mr-1"
                                    @click="openEditModal(a)"
                                >
                                    Edit
                                </button>
                                <button
                                    v-if="can_manage"
                                    type="button"
                                    class="ui-btn ui-btn-sm ui-btn-secondary text-red-700 dark:text-red-400"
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
                        class="ui-btn ui-btn-sm ui-btn-secondary"
                    >
                        Sebelumnya
                    </button>
                    <button
                        type="button"
                        :disabled="page === totalPages"
                        @click="changePage(page + 1)"
                        class="ui-btn ui-btn-sm ui-btn-secondary"
                    >
                        Selanjutnya
                    </button>
                </div>
            </div>
        </div>

        <!-- Modal Create/Edit -->
        <BaseDialog
            :open="showModal"
            :title="editAssessment ? 'Edit Penilaian' : 'Tambah Penilaian'"
            @close="closeModal"
        >
            <form class="space-y-4" @submit.prevent="submit">
                <p v-for="(messages, field) in errors" :key="field" class="text-sm text-red-600 dark:text-red-400">
                    {{ messages[0] }}
                </p>

                <FormField label="Karyawan" required :error="errors.employee_id">
                    <SelectMenu v-model="form.employee_id" required :options="employeeOptions" />
                </FormField>

                <FormField label="Periode" required :error="errors.period">
                    <BaseInput v-model="form.period" type="month" required />
                </FormField>

                <FormField label="Dimensi" required :error="errors.dimension">
                    <SelectMenu
                        v-model="form.dimension"
                        required
                        :options="dimensionOptions"
                        placeholder="Pilih dimensi"
                    />
                </FormField>

                <div class="flex flex-col gap-4 sm:flex-row sm:gap-2">
                    <FormField label="Feedback Positif" required :error="errors.positive_feedback" class="flex-1">
                        <BaseInput v-model="form.positive_feedback" type="number" min="0" required />
                    </FormField>

                    <FormField label="Total Feedback" required :error="errors.total_feedback">
                        <BaseInput v-model="form.total_feedback" type="number" min="0" required />
                    </FormField>
                </div>

                <FormField label="Sumber">
                    <SelectMenu v-model="form.source" :options="sourceOptions" />
                </FormField>

                <FormField label="Catatan (opsional)">
                    <BaseTextarea v-model="form.note" rows="3" placeholder="Catatan tambahan..." />
                </FormField>

                <div class="flex justify-end gap-2 pt-2">
                    <button type="button" class="ui-btn ui-btn-secondary" @click="closeModal">Batal</button>
                    <button type="submit" class="ui-btn ui-btn-primary" :disabled="processing">
                        {{ processing ? 'Menyimpan…' : 'Simpan' }}
                    </button>
                </div>
            </form>
        </BaseDialog>
    </div>
</template>
