<script setup lang="ts">
import { computed, reactive, ref } from 'vue';
import { router } from '@inertiajs/vue3';

import ScopeToggle from '@/components/ui/ScopeToggle.vue';
import type { RequestPayload } from '@inertiajs/core';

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

const inputClass =
    'rounded border border-zinc-300 bg-white px-2 py-1.5 text-sm dark:border-zinc-700 dark:bg-zinc-800 dark:text-zinc-100';
const labelClass = 'flex flex-col gap-1 text-xs text-zinc-500 dark:text-zinc-400';
const cardClass = 'rounded-lg border border-zinc-200 bg-white p-4 shadow-sm dark:border-zinc-800 dark:bg-zinc-900';
const buttonClass =
    'rounded-md bg-indigo-600 px-3 py-1.5 text-sm font-semibold text-white shadow-sm hover:bg-indigo-500 disabled:cursor-not-allowed disabled:opacity-50';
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
            class="rounded border border-red-200 bg-red-50 px-3 py-2 text-sm text-red-700 dark:border-red-900 dark:bg-red-950 dark:text-red-300"
        >
            <p v-for="(messages, field) in errors" :key="field">{{ messages[0] }}</p>
        </div>

        <div class="grid gap-4 lg:grid-cols-2">
            <!-- Plan item -->
            <section :class="cardClass">
                <h2 class="text-sm font-semibold text-zinc-900 dark:text-zinc-100">Plan item</h2>
                <form class="mt-3 grid gap-2 sm:grid-cols-2" @submit.prevent="submitPlan">
                    <label :class="labelClass">
                        Karyawan
                        <select v-model="planForm.employee_id" required :class="inputClass">
                            <option v-for="employee in employees" :key="employee.id" :value="String(employee.id)">
                                {{ employee.name }}
                            </option>
                        </select>
                    </label>
                    <label :class="labelClass">
                        Minggu (dinormalisasi ke Senin)
                        <input v-model="planForm.week" type="date" required :class="inputClass" />
                    </label>
                    <label :class="labelClass">
                        Produk
                        <select v-model="planForm.product_code" required :class="inputClass">
                            <option v-for="product in products" :key="product.code" :value="product.code">
                                {{ product.name }}
                            </option>
                        </select>
                    </label>
                    <label :class="labelClass">
                        Prioritas
                        <select v-model="planForm.priority" :class="inputClass">
                            <option v-for="code in priorities" :key="code" :value="code">
                                {{ optionLabel(priorityLabels, code) }}
                            </option>
                        </select>
                    </label>
                    <label :class="[labelClass, 'sm:col-span-2']">
                        Judul
                        <input v-model="planForm.title" type="text" required maxlength="500" :class="inputClass" />
                    </label>
                    <label :class="labelClass">
                        Tanggal eksekusi
                        <input v-model="planForm.exec_date" type="date" :class="inputClass" />
                    </label>
                    <label :class="labelClass">
                        Status
                        <select v-model="planForm.status" :class="inputClass">
                            <option v-for="code in statuses" :key="code" :value="code">
                                {{ optionLabel(statusLabels, code) }}
                            </option>
                        </select>
                    </label>
                    <label :class="labelClass">
                        Tanggal selesai
                        <input v-model="planForm.done_date" type="date" :class="inputClass" />
                    </label>
                    <label :class="labelClass">
                        Blocker
                        <input v-model="planForm.blocker" type="text" :class="inputClass" />
                    </label>
                    <button type="submit" :disabled="processing" :class="buttonClass">Simpan plan</button>
                </form>
            </section>

            <!-- Catatan -->
            <section :class="cardClass">
                <h2 class="text-sm font-semibold text-zinc-900 dark:text-zinc-100">Catatan</h2>
                <form class="mt-3 grid gap-2" @submit.prevent="submitNote">
                    <div class="grid gap-2 sm:grid-cols-2">
                        <label :class="labelClass">
                            Karyawan
                            <select v-model="noteForm.employee_id" required :class="inputClass">
                                <option v-for="employee in employees" :key="employee.id" :value="String(employee.id)">
                                    {{ employee.name }}
                                </option>
                            </select>
                        </label>
                        <label :class="labelClass">
                            Jenis
                            <select v-model="noteForm.kind" :class="inputClass">
                                <option v-for="kind in kinds" :key="kind" :value="kind">
                                    {{ optionLabel(kindLabels, kind) }}
                                </option>
                            </select>
                        </label>
                    </div>
                    <label :class="labelClass">
                        Judul
                        <input v-model="noteForm.title" type="text" required maxlength="200" :class="inputClass" />
                    </label>
                    <label :class="labelClass">
                        Detail
                        <textarea v-model="noteForm.detail" rows="3" required :class="inputClass" />
                    </label>
                    <label :class="labelClass">
                        Tanggal kejadian
                        <input v-model="noteForm.occurred_at" type="date" required :class="inputClass" />
                    </label>
                    <button type="submit" :disabled="processing" :class="buttonClass">Simpan catatan</button>
                </form>
            </section>

            <!-- Worklog -->
            <section :class="cardClass">
                <h2 class="text-sm font-semibold text-zinc-900 dark:text-zinc-100">Worklog</h2>
                <form class="mt-3 grid gap-2 sm:grid-cols-2" @submit.prevent="submitWorklog">
                    <label :class="labelClass">
                        Karyawan
                        <select v-model="worklogForm.employee_id" required :class="inputClass">
                            <option v-for="employee in employees" :key="employee.id" :value="String(employee.id)">
                                {{ employee.name }}
                            </option>
                        </select>
                    </label>
                    <label :class="labelClass">
                        ID task TaskMgr
                        <input
                            v-model="worklogForm.task_external_id"
                            type="text"
                            required
                            :class="inputClass"
                            placeholder="mis. 12345"
                        />
                    </label>
                    <label :class="labelClass">
                        Tanggal kerja
                        <input v-model="worklogForm.work_date" type="date" required :class="inputClass" />
                    </label>
                    <label :class="labelClass">
                        Jam
                        <input
                            v-model="worklogForm.hours"
                            type="text"
                            inputmode="decimal"
                            required
                            :class="inputClass"
                            placeholder="1.50"
                        />
                    </label>
                    <label :class="[labelClass, 'sm:col-span-2']">
                        Uraian
                        <textarea v-model="worklogForm.description" rows="3" required :class="inputClass" />
                    </label>
                    <button type="submit" :disabled="processing" :class="buttonClass">Simpan worklog</button>
                </form>
            </section>

            <!-- Penilaian -->
            <section :class="cardClass">
                <h2 class="text-sm font-semibold text-zinc-900 dark:text-zinc-100">Penilaian</h2>
                <form class="mt-3 grid gap-2 sm:grid-cols-2" @submit.prevent="submitAssessment">
                    <label :class="labelClass">
                        Karyawan
                        <select v-model="assessmentForm.employee_id" required :class="inputClass">
                            <option v-for="employee in employees" :key="employee.id" :value="String(employee.id)">
                                {{ employee.name }}
                            </option>
                        </select>
                    </label>
                    <label :class="labelClass">
                        Periode (YYYY-MM)
                        <input
                            v-model="assessmentForm.period"
                            type="text"
                            required
                            maxlength="7"
                            :class="inputClass"
                            placeholder="2026-11"
                        />
                    </label>
                    <label :class="labelClass">
                        Dimensi
                        <select v-model="assessmentForm.dimension" :class="inputClass">
                            <option v-for="dimension in dimensions" :key="dimension" :value="dimension">
                                {{ optionLabel(dimensionLabels, dimension) }}
                            </option>
                        </select>
                    </label>
                    <label :class="labelClass">
                        Feedback positif
                        <input v-model="assessmentForm.positive_feedback" type="number" min="0" :class="inputClass" />
                    </label>
                    <label :class="labelClass">
                        Total feedback
                        <input v-model="assessmentForm.total_feedback" type="number" min="0" :class="inputClass" />
                    </label>
                    <label :class="[labelClass, 'sm:col-span-2']">
                        Catatan
                        <input v-model="assessmentForm.note" type="text" :class="inputClass" />
                    </label>
                    <button type="submit" :disabled="processing" :class="buttonClass">Simpan penilaian</button>
                </form>
            </section>
        </div>

        <section :class="cardClass">
            <h2 class="text-sm font-semibold text-zinc-900 dark:text-zinc-100">Terakhir di-backfill</h2>
            <div class="mt-3 grid gap-4 sm:grid-cols-2">
                <div v-for="group in recentGroups" :key="group.key">
                    <h3 class="text-xs font-medium uppercase tracking-wide text-zinc-500">{{ group.title }}</h3>
                    <ul class="mt-1 divide-y divide-zinc-200 text-xs dark:divide-zinc-800">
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
