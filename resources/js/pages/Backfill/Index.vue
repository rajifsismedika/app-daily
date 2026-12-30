<script setup lang="ts">
import { computed, reactive, ref } from 'vue';
import { router } from '@inertiajs/vue3';

import ScopeToggle from '@/components/ui/ScopeToggle.vue';
import type { RequestPayload } from '@inertiajs/core';
import DateInput from '@/components/ui/DateInput.vue';
import SelectMenu from '@/components/ui/SelectMenu.vue';
import FormField from '@/components/ui/FormField.vue';
import BaseInput from '@/components/ui/BaseInput.vue';
import BaseTextarea from '@/components/ui/BaseTextarea.vue';

interface EmployeeOption {
    id: number;
    name: string;
}

interface ProductOption {
    code: string;
    name: string;
}

interface BackfillRow {
    id: number;
    employee: string;
    summary: string;
    occurred_on: string;
    backfilled_at: string;
    backfilled_by: string;
}

const props = defineProps<{
    scope: string;
    team_size: number;
    employees: EmployeeOption[];
    products: ProductOption[];
    plan_items: BackfillRow[];
    notes: BackfillRow[];
    worklogs: BackfillRow[];
    assessments: BackfillRow[];
    default_week: string;
    default_work_date: string;
    default_period: string;
    kinds: string[];
    dimensions: string[];
    priorities: string[];
    statuses: string[];
}>();

const errors = reactive<Record<string, string[]>>({});
const processing = ref(false);

function clearErrors() {
    for (const key of Object.keys(errors)) delete errors[key];
}

function submit(url: string, payload: RequestPayload) {
    if (processing.value) return;

    router.post(url, payload, {
        preserveScroll: true,
        onStart: () => {
            processing.value = true;
            clearErrors();
        },
        onFinish: () => {
            processing.value = false;
        },
        onError: (bag) => {
            clearErrors();
            Object.assign(errors, bag);
        },
    });
}

// Backfill writes the past, so every form starts on a past date the server already computed.
const firstEmployee = props.employees.length > 0 ? String(props.employees[0].id) : '';

const planForm = reactive({
    employee_id: firstEmployee,
    week: props.default_week,
    product_code: props.products.length > 0 ? props.products[0].code : '',
    title: '',
    exec_date: '',
    done_date: '',
    priority: 'medium',
    status: 'not_started',
    blocker: '',
    is_adhoc: false,
});

const noteForm = reactive({
    employee_id: firstEmployee,
    kind: 'training',
    title: '',
    detail: '',
    occurred_at: props.default_work_date,
});

const worklogForm = reactive({
    employee_id: firstEmployee,
    task_external_id: '',
    work_date: props.default_work_date,
    hours: '1.00',
    description: '',
});

const assessmentForm = reactive({
    employee_id: firstEmployee,
    period: props.default_period,
    dimension: 'team_communication',
    positive_feedback: 0,
    total_feedback: 0,
    note: '',
});

function submitPlan() {
    submit('/backfill/plans', {
        employee_id: Number(planForm.employee_id),
        week: planForm.week,
        product_code: planForm.product_code,
        title: planForm.title,
        exec_date: planForm.exec_date || null,
        done_date: planForm.done_date || null,
        priority: planForm.priority,
        status: planForm.status,
        blocker: planForm.blocker || null,
        is_adhoc: planForm.is_adhoc,
    });
}

function submitNote() {
    submit('/notes/backfill', {
        employee_id: Number(noteForm.employee_id),
        kind: noteForm.kind,
        title: noteForm.title,
        detail: noteForm.detail,
        occurred_at: noteForm.occurred_at,
    });
}

function submitWorklog() {
    submit('/backfill/worklogs', {
        employee_id: Number(worklogForm.employee_id),
        task_external_id: worklogForm.task_external_id,
        work_date: worklogForm.work_date,
        hours: worklogForm.hours,
        description: worklogForm.description,
    });
}

function submitAssessment() {
    submit('/backfill/assessments', {
        employee_id: Number(assessmentForm.employee_id),
        period: assessmentForm.period,
        dimension: assessmentForm.dimension,
        positive_feedback: Number(assessmentForm.positive_feedback),
        total_feedback: Number(assessmentForm.total_feedback),
        note: assessmentForm.note || null,
    });
}

function optionLabel(map: Record<string, string>, code: string): string {
    return map[code] ?? code;
}

const kindLabels: Record<string, string> = {
    training: 'Training',
    documentation: 'Dokumentasi',
    sharing: 'Sharing',
    code_review: 'Code Review',
    process_improvement: 'Process Improvement',
};

const dimensionLabels: Record<string, string> = {
    team_communication: 'Komunikasi Tim',
    stakeholder: 'Stakeholder',
};

const priorityLabels: Record<string, string> = { high: 'High', medium: 'Medium', low: 'Low' };

const statusLabels: Record<string, string> = {
    not_started: 'Not Started',
    in_progress: 'In Progress',
    blocked: 'Blocked',
    done: 'Done',
    declined: 'Declined',
};

const recentGroups = computed(() => [
    { key: 'plan', title: 'Plan item', rows: props.plan_items },
    { key: 'notes', title: 'Catatan', rows: props.notes },
    { key: 'worklogs', title: 'Worklog', rows: props.worklogs },
    { key: 'assessments', title: 'Penilaian', rows: props.assessments },
]);

const cardClass = 'ui-card p-4 sm:p-6';
const buttonClass = 'ui-btn ui-btn-primary justify-self-start';

const employeeOptions = computed(() =>
    props.employees.map((employee) => ({ value: String(employee.id), label: employee.name })),
);
const productOptions = computed(() => props.products.map((product) => ({ value: product.code, label: product.name })));
const priorityOptions = computed(() =>
    props.priorities.map((code) => ({ value: code, label: optionLabel(priorityLabels, code) })),
);
const statusOptions = computed(() =>
    props.statuses.map((code) => ({ value: code, label: optionLabel(statusLabels, code) })),
);
const kindOptions = computed(() => props.kinds.map((kind) => ({ value: kind, label: optionLabel(kindLabels, kind) })));
const dimensionOptions = computed(() =>
    props.dimensions.map((dimension) => ({ value: dimension, label: optionLabel(dimensionLabels, dimension) })),
);
</script>

<template>
    <div class="flex flex-col gap-4">
        <ScopeToggle :scope="scope" :team-size="team_size" />

        <div>
            <h1 class="text-2xl font-semibold text-zinc-900 dark:text-zinc-100">Backfill</h1>
            <p class="text-sm text-zinc-500 dark:text-zinc-400">
                Catat plan, catatan, worklog dan penilaian untuk tanggal lampau atas nama karyawan. Semua entri diberi
                tanda Backfill.
            </p>
        </div>

        <div
            v-if="Object.keys(errors).length > 0"
            class="rounded-xl border border-red-200 bg-red-50 px-3 py-2 text-sm text-red-700 dark:border-red-900 dark:bg-red-950 dark:text-red-300"
        >
            <p v-for="(messages, field) in errors" :key="field">{{ messages[0] }}</p>
        </div>

        <div class="grid gap-4 lg:grid-cols-2">
            <!-- Plan item -->
            <section :class="cardClass">
                <h2 class="text-lg font-semibold text-zinc-900 dark:text-zinc-100">Plan item</h2>
                <form class="mt-3 grid gap-2 sm:grid-cols-2" @submit.prevent="submitPlan">
                    <FormField label="Karyawan">
                        <SelectMenu v-model="planForm.employee_id" required :options="employeeOptions" />
                    </FormField>
                    <FormField label="Minggu (dinormalisasi ke Senin)">
                        <DateInput v-model="planForm.week" required />
                    </FormField>
                    <FormField label="Produk">
                        <SelectMenu v-model="planForm.product_code" required :options="productOptions" />
                    </FormField>
                    <FormField label="Prioritas">
                        <SelectMenu v-model="planForm.priority" :options="priorityOptions" />
                    </FormField>
                    <FormField label="Judul" class="sm:col-span-2">
                        <BaseInput v-model="planForm.title" type="text" required maxlength="500" />
                    </FormField>
                    <FormField label="Tanggal eksekusi">
                        <DateInput v-model="planForm.exec_date" />
                    </FormField>
                    <FormField label="Status">
                        <SelectMenu v-model="planForm.status" :options="statusOptions" />
                    </FormField>
                    <FormField label="Tanggal selesai">
                        <DateInput v-model="planForm.done_date" />
                    </FormField>
                    <FormField label="Blocker">
                        <BaseInput v-model="planForm.blocker" type="text" />
                    </FormField>
                    <button type="submit" :disabled="processing" :class="buttonClass">Simpan plan</button>
                </form>
            </section>

            <!-- Catatan -->
            <section :class="cardClass">
                <h2 class="text-lg font-semibold text-zinc-900 dark:text-zinc-100">Catatan</h2>
                <form class="mt-3 grid gap-2" @submit.prevent="submitNote">
                    <div class="grid gap-2 sm:grid-cols-2">
                        <FormField label="Karyawan">
                            <SelectMenu v-model="noteForm.employee_id" required :options="employeeOptions" />
                        </FormField>
                        <FormField label="Jenis">
                            <SelectMenu v-model="noteForm.kind" :options="kindOptions" />
                        </FormField>
                    </div>
                    <FormField label="Judul">
                        <BaseInput v-model="noteForm.title" type="text" required maxlength="200" />
                    </FormField>
                    <FormField label="Detail">
                        <BaseTextarea v-model="noteForm.detail" rows="3" required />
                    </FormField>
                    <FormField label="Tanggal kejadian">
                        <DateInput v-model="noteForm.occurred_at" required />
                    </FormField>
                    <button type="submit" :disabled="processing" :class="buttonClass">Simpan catatan</button>
                </form>
            </section>

            <!-- Worklog -->
            <section :class="cardClass">
                <h2 class="text-lg font-semibold text-zinc-900 dark:text-zinc-100">Worklog</h2>
                <form class="mt-3 grid gap-2 sm:grid-cols-2" @submit.prevent="submitWorklog">
                    <FormField label="Karyawan">
                        <SelectMenu v-model="worklogForm.employee_id" required :options="employeeOptions" />
                    </FormField>
                    <FormField label="ID task TaskMgr">
                        <BaseInput
                            v-model="worklogForm.task_external_id"
                            type="text"
                            required
                            placeholder="mis. 12345"
                        />
                    </FormField>
                    <FormField label="Tanggal kerja">
                        <DateInput v-model="worklogForm.work_date" required />
                    </FormField>
                    <FormField label="Jam">
                        <BaseInput
                            v-model="worklogForm.hours"
                            type="text"
                            inputmode="decimal"
                            required
                            placeholder="1.50"
                        />
                    </FormField>
                    <FormField label="Uraian" class="sm:col-span-2">
                        <BaseTextarea v-model="worklogForm.description" rows="3" required />
                    </FormField>
                    <button type="submit" :disabled="processing" :class="buttonClass">Simpan worklog</button>
                </form>
            </section>

            <!-- Penilaian -->
            <section :class="cardClass">
                <h2 class="text-lg font-semibold text-zinc-900 dark:text-zinc-100">Penilaian</h2>
                <form class="mt-3 grid gap-2 sm:grid-cols-2" @submit.prevent="submitAssessment">
                    <FormField label="Karyawan">
                        <SelectMenu v-model="assessmentForm.employee_id" required :options="employeeOptions" />
                    </FormField>
                    <FormField label="Periode (YYYY-MM)">
                        <BaseInput
                            v-model="assessmentForm.period"
                            type="text"
                            required
                            maxlength="7"
                            placeholder="2026-11"
                        />
                    </FormField>
                    <FormField label="Dimensi">
                        <SelectMenu v-model="assessmentForm.dimension" :options="dimensionOptions" />
                    </FormField>
                    <FormField label="Feedback positif">
                        <BaseInput v-model="assessmentForm.positive_feedback" type="number" min="0" />
                    </FormField>
                    <FormField label="Total feedback">
                        <BaseInput v-model="assessmentForm.total_feedback" type="number" min="0" />
                    </FormField>
                    <FormField label="Catatan" class="sm:col-span-2">
                        <BaseInput v-model="assessmentForm.note" type="text" />
                    </FormField>
                    <button type="submit" :disabled="processing" :class="buttonClass">Simpan penilaian</button>
                </form>
            </section>
        </div>

        <section :class="cardClass">
            <h2 class="text-lg font-semibold text-zinc-900 dark:text-zinc-100">Terakhir di-backfill</h2>
            <div class="mt-3 grid gap-4 sm:grid-cols-2">
                <div v-for="group in recentGroups" :key="group.key">
                    <h3 class="text-xs font-medium uppercase tracking-wide text-zinc-500">{{ group.title }}</h3>
                    <ul class="mt-1 divide-y divide-zinc-100 text-xs dark:divide-zinc-800">
                        <li v-for="row in group.rows" :key="row.id" class="flex items-center gap-2 py-1">
                            <span
                                class="inline-flex shrink-0 items-center rounded-full bg-amber-100 px-1.5 py-0.5 text-[10px] font-medium text-amber-800 dark:bg-amber-900/40 dark:text-amber-300"
                            >
                                Backfill
                            </span>
                            <span
                                class="truncate font-medium text-zinc-900 dark:text-zinc-100"
                                :title="`${row.employee} · ${row.summary}`"
                            >
                                {{ row.employee }} · {{ row.summary }}
                            </span>
                            <span class="ml-auto whitespace-nowrap text-zinc-500">{{ row.occurred_on }}</span>
                            <span class="whitespace-nowrap text-zinc-400" :title="`Diisi ${row.backfilled_by}`">
                                {{ row.backfilled_at }}
                            </span>
                        </li>
                        <li v-if="group.rows.length === 0" class="py-1 text-zinc-500">Belum ada.</li>
                    </ul>
                </div>
            </div>
        </section>
    </div>
</template>
