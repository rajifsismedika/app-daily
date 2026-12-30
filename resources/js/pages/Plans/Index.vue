<script setup lang="ts">
import { computed, reactive, ref } from 'vue';
import { router } from '@inertiajs/vue3';

import TaskEstimatePanel from '@/components/tasks/TaskEstimatePanel.vue';
import DateInput from '@/components/ui/DateInput.vue';
import SelectMenu from '@/components/ui/SelectMenu.vue';
import FormField from '@/components/ui/FormField.vue';
import BaseInput from '@/components/ui/BaseInput.vue';

interface PlanRow {
    id: number;
    product_code: string;
    title: string;
    exec_date: string | null;
    priority: string;
    is_adhoc: boolean;
    carry_over: boolean;
    blocker: string | null;
    status: string;
    done_date: string | null;
    task_external_id: string | null;
    // `lead_hours` is only sent to users who manage estimates.
    estimate: { developers: { name: string; hours: string }[]; lead_hours?: string | null } | null;
}

interface UnplannedDone {
    external_id: string;
    title: string;
    product_code: string;
    done_date: string;
}

interface EmployeeOption {
    id: number;
    name: string;
}

interface ProductOption {
    code: string;
    name: string;
}

const props = defineProps<{
    week: string;
    employee_id: number;
    can_manage: boolean;
    can_manage_estimates: boolean;
    employees: EmployeeOption[];
    plan: PlanRow[];
    unplanned_done: UnplannedDone[];
    products: ProductOption[];
}>();

const priorityOptions = [
    { value: 'high', label: 'High' },
    { value: 'medium', label: 'Medium' },
    { value: 'low', label: 'Low' },
];

const statusOptions = [
    { value: 'not_started', label: 'Not Started' },
    { value: 'in_progress', label: 'In Progress' },
    { value: 'blocked', label: 'Blocked' },
    { value: 'done', label: 'Done' },
    { value: 'declined', label: 'Declined' },
];

// The server owns the week and the employee, so every navigation carries the current selection.
function query(overrides: Record<string, string> = {}): Record<string, string> {
    return {
        week: props.week,
        ...(props.can_manage ? { employee: String(props.employee_id) } : {}),
        ...overrides,
    };
}

const exportUrl = computed(() => `/plans/export?${new URLSearchParams(query()).toString()}`);

function changeWeek(value: string) {
    if (!value || value === props.week) return;
    router.get('/plans', query({ week: value }), { preserveScroll: true });
}

function changeEmployee(value: string) {
    router.get('/plans', query({ employee: value }), { preserveScroll: true });
}

function productLabel(code: string): string {
    return props.products.find((product) => product.code === code)?.name ?? code;
}

function priorityLabel(code: string): string {
    return priorityOptions.find((option) => option.value === code)?.label ?? code;
}

function statusLabel(code: string): string {
    return statusOptions.find((option) => option.value === code)?.label ?? code;
}

function statusClass(code: string): string {
    switch (code) {
        case 'done':
            return 'bg-emerald-100 text-emerald-800 dark:bg-emerald-900 dark:text-emerald-300';
        case 'in_progress':
            return 'bg-blue-100 text-blue-800 dark:bg-blue-900 dark:text-blue-300';
        case 'blocked':
            return 'bg-red-100 text-red-800 dark:bg-red-900 dark:text-red-300';
        case 'declined':
            return 'bg-zinc-200 text-zinc-700 dark:bg-zinc-700 dark:text-zinc-300';
        default:
            return 'bg-zinc-100 text-zinc-700 dark:bg-zinc-800 dark:text-zinc-300';
    }
}

const errors = reactive<Record<string, string[]>>({});

function clearErrors() {
    for (const key of Object.keys(errors)) delete errors[key];
}

const editing = ref<number | null>(null);
const estimating = ref<number | null>(null);
const form = reactive({
    product_code: '',
    title: '',
    exec_date: '',
    priority: 'medium',
    status: 'not_started',
    blocker: '',
    done_date: '',
    is_adhoc: false,
});

const draft = reactive({
    product_code: '',
    title: '',
    exec_date: '',
    priority: 'medium',
    is_adhoc: false,
});

function startEdit(row: PlanRow) {
    editing.value = row.id;
    form.product_code = row.product_code;
    form.title = row.title;
    form.exec_date = row.exec_date ?? '';
    form.priority = row.priority;
    form.status = row.status;
    form.blocker = row.blocker ?? '';
    form.done_date = row.done_date ?? '';
    form.is_adhoc = row.is_adhoc;
    clearErrors();
}

function cancelEdit() {
    editing.value = null;
}

function save(row: PlanRow) {
    router.put(
        `/plans/${row.id}`,
        {
            product_code: form.product_code,
            title: form.title,
            exec_date: form.exec_date,
            priority: form.priority,
            status: form.status,
            blocker: form.blocker,
            done_date: form.done_date,
            is_adhoc: form.is_adhoc,
        },
        {
            preserveScroll: true,
            onSuccess: () => {
                editing.value = null;
            },
            onError: (bag) => {
                clearErrors();
                Object.assign(errors, bag);
            },
        },
    );
}

function remove(row: PlanRow) {
    if (!confirm(`Hapus rencana "${row.title}"?`)) return;
    router.delete(`/plans/${row.id}`, { preserveScroll: true });
}

function add() {
    router.post(
        '/plans',
        {
            week: props.week,
            employee_id: props.employee_id,
            product_code: draft.product_code,
            title: draft.title,
            exec_date: draft.exec_date,
            priority: draft.priority,
            status: 'not_started',
            is_adhoc: draft.is_adhoc,
        },
        {
            preserveScroll: true,
            onSuccess: () => {
                draft.title = '';
                draft.exec_date = '';
                draft.is_adhoc = false;
                clearErrors();
            },
            onError: (bag) => {
                clearErrors();
                Object.assign(errors, bag);
            },
        },
    );
}

function carryOver() {
    router.post('/plans/carry-over', { week: props.week, employee_id: props.employee_id }, { preserveScroll: true });
}

const employeeOptions = computed(() =>
    props.employees.map((employee) => ({ value: String(employee.id), label: employee.name })),
);
const productOptions = computed(() =>
    props.products.map((product) => ({ value: product.code, label: `${product.code} · ${product.name}` })),
);

/** Keeps the row's own product choosable after it left the product list. */
function productOptionsFor(code: string) {
    const known = productOptions.value.some((option) => option.value === code);
    return known ? productOptions.value : [...productOptions.value, { value: code, label: code }];
}
</script>

<template>
    <div class="flex flex-col gap-4">
        <div class="flex flex-col gap-3 lg:flex-row lg:items-end lg:justify-between">
            <div>
                <h1 class="text-2xl font-semibold text-zinc-900 dark:text-zinc-100">Plan POA</h1>
                <p class="text-sm text-zinc-500 dark:text-zinc-400">
                    Minggu {{ week }} · {{ plan.length }} baris rencana · {{ unplanned_done.length }} selesai tak
                    terencana
                </p>
            </div>

            <div class="flex flex-wrap items-end gap-2">
                <FormField label="Minggu">
                    <DateInput :model-value="week" variant="filter" class="w-40" @update:model-value="changeWeek" />
                </FormField>

                <FormField label="Karyawan" v-if="can_manage">
                    <SelectMenu
                        :model-value="String(employee_id)"
                        @update:model-value="changeEmployee"
                        :options="employeeOptions"
                        variant="filter"
                    />
                </FormField>

                <button type="button" class="ui-btn ui-btn-secondary" @click="carryOver">
                    Carry over dari minggu lalu
                </button>

                <a :href="exportUrl" class="ui-btn ui-btn-secondary"> Ekspor TSV </a>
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
                            <th class="px-3 py-2.5">Judul</th>
                            <th class="px-3 py-2.5">Produk</th>
                            <th class="px-3 py-2.5">Eksekusi</th>
                            <th class="px-3 py-2.5">Prioritas</th>
                            <th class="px-3 py-2.5">Status</th>
                            <th class="px-3 py-2.5">Estimasi</th>
                            <th class="px-3 py-2.5">Blocker</th>
                            <th class="px-3 py-2.5">Selesai</th>
                            <th class="px-3 py-2.5"></th>
                        </tr>
                    </thead>
                    <tbody class="divide-y divide-zinc-100 dark:divide-zinc-800">
                        <template v-for="row in plan" :key="row.id">
                            <tr class="hover:bg-zinc-50 dark:hover:bg-zinc-800/50">
                                <td class="max-w-xs px-3 py-2.5">
                                    <BaseInput
                                        v-if="editing === row.id"
                                        v-model="form.title"
                                        type="text"
                                        size="sm"
                                        class="min-w-56"
                                    />
                                    <template v-else>
                                        <span class="text-zinc-900 dark:text-zinc-100">{{ row.title }}</span>
                                        <span
                                            v-if="row.carry_over"
                                            class="ml-1 inline-flex items-center rounded-full px-1.5 py-0.5 text-[10px] font-medium bg-amber-100 text-amber-800 dark:bg-amber-900/40 dark:text-amber-300"
                                            title="Dibawa dari minggu lalu"
                                        >
                                            carry over
                                        </span>
                                        <span
                                            v-if="row.is_adhoc"
                                            class="ml-1 inline-flex items-center rounded-full px-1.5 py-0.5 text-[10px] font-medium bg-purple-100 text-purple-800 dark:bg-purple-900/40 dark:text-purple-300"
                                        >
                                            adhoc
                                        </span>
                                    </template>
                                </td>
                                <td class="px-3 py-2.5">
                                    <SelectMenu
                                        v-if="editing === row.id"
                                        v-model="form.product_code"
                                        :options="productOptionsFor(row.product_code)"
                                        size="sm"
                                        class="w-40"
                                    />
                                    <span
                                        v-else
                                        class="font-mono text-zinc-700 dark:text-zinc-300"
                                        :title="productLabel(row.product_code)"
                                    >
                                        {{ row.product_code }}
                                    </span>
                                </td>
                                <td class="px-3 py-2.5">
                                    <DateInput
                                        v-if="editing === row.id"
                                        v-model="form.exec_date"
                                        size="sm"
                                        class="w-36"
                                    />
                                    <span v-else class="text-zinc-500">{{ row.exec_date ?? '—' }}</span>
                                </td>
                                <td class="px-3 py-2.5">
                                    <SelectMenu
                                        v-if="editing === row.id"
                                        v-model="form.priority"
                                        :options="priorityOptions"
                                        size="sm"
                                        class="w-28"
                                    />
                                    <span v-else class="text-zinc-700 dark:text-zinc-300">{{
                                        priorityLabel(row.priority)
                                    }}</span>
                                </td>
                                <td class="px-3 py-2.5">
                                    <SelectMenu
                                        v-if="editing === row.id"
                                        v-model="form.status"
                                        :options="statusOptions"
                                        size="sm"
                                        class="w-36"
                                    />
                                    <span
                                        v-else
                                        class="inline-flex items-center rounded-full px-2 py-0.5 text-[11px] font-medium"
                                        :class="statusClass(row.status)"
                                    >
                                        {{ statusLabel(row.status) }}
                                    </span>
                                </td>
                                <td class="whitespace-nowrap px-3 py-2.5">
                                    <button
                                        v-if="row.task_external_id"
                                        type="button"
                                        class="text-left hover:underline"
                                        :aria-expanded="estimating === row.id"
                                        @click="estimating = estimating === row.id ? null : row.id"
                                    >
                                        <span v-if="can_manage_estimates" class="block">
                                            <span v-if="row.estimate?.lead_hours"
                                                >Lead {{ row.estimate.lead_hours }} jam</span
                                            >
                                            <span v-else class="text-amber-700 dark:text-amber-400"
                                                >belum diestimasi Lead</span
                                            >
                                        </span>
                                        <template v-if="row.estimate?.developers.length">
                                            <span
                                                v-for="(developer, index) in row.estimate.developers"
                                                :key="index"
                                                class="block text-zinc-500"
                                            >
                                                Dev
                                                <template v-if="can_manage_estimates">{{ developer.name }}</template>
                                                {{ developer.hours }} jam
                                            </span>
                                        </template>
                                        <span v-else class="block text-zinc-500">
                                            Dev
                                            <span class="text-amber-700 dark:text-amber-400">belum diestimasi</span>
                                        </span>
                                    </button>
                                    <span v-else class="text-zinc-500" title="Baris ini tidak terhubung ke task TaskMgr"
                                        >—</span
                                    >
                                </td>
                                <td class="max-w-[14rem] px-3 py-2.5">
                                    <BaseInput
                                        v-if="editing === row.id"
                                        v-model="form.blocker"
                                        type="text"
                                        size="sm"
                                        class="min-w-36"
                                    />
                                    <span v-else class="text-zinc-500">{{ row.blocker || '—' }}</span>
                                </td>
                                <td class="px-3 py-2.5">
                                    <DateInput
                                        v-if="editing === row.id"
                                        v-model="form.done_date"
                                        size="sm"
                                        class="w-36"
                                    />
                                    <span v-else class="text-zinc-500">{{ row.done_date ?? '—' }}</span>
                                </td>
                                <td class="whitespace-nowrap px-3 py-2.5 text-right">
                                    <template v-if="editing === row.id">
                                        <button
                                            type="button"
                                            class="mr-2 font-medium text-emerald-600 hover:text-emerald-900"
                                            @click="save(row)"
                                        >
                                            Simpan
                                        </button>
                                        <button
                                            type="button"
                                            class="text-zinc-500 hover:text-zinc-900"
                                            @click="cancelEdit"
                                        >
                                            Batal
                                        </button>
                                    </template>
                                    <template v-else>
                                        <button
                                            type="button"
                                            class="mr-2 font-medium text-indigo-600 hover:text-indigo-800"
                                            @click="startEdit(row)"
                                        >
                                            Ubah
                                        </button>
                                        <button
                                            type="button"
                                            class="text-red-600 hover:text-red-900"
                                            @click="remove(row)"
                                        >
                                            Hapus
                                        </button>
                                    </template>
                                </td>
                            </tr>
                            <tr v-if="estimating === row.id && row.task_external_id">
                                <td colspan="9" class="bg-zinc-50 px-3 py-2 dark:bg-zinc-800/50">
                                    <TaskEstimatePanel :external-id="row.task_external_id" />
                                </td>
                            </tr>
                        </template>
                        <tr v-if="plan.length === 0">
                            <td colspan="9" class="px-2 py-6 text-center text-sm text-zinc-500">
                                Belum ada rencana untuk minggu ini.
                            </td>
                        </tr>
                    </tbody>
                </table>
            </div>
        </div>

        <div class="ui-card p-4 sm:p-6">
            <h2 class="mb-4 text-lg font-semibold text-zinc-900 dark:text-zinc-100">Tambah rencana</h2>
            <form class="flex flex-wrap items-end gap-3" @submit.prevent="add">
                <FormField label="Produk">
                    <SelectMenu
                        v-model="draft.product_code"
                        required
                        :options="productOptions"
                        placeholder="Pilih produk"
                        class="min-w-40"
                    />
                </FormField>
                <FormField label="Judul pekerjaan" class="min-w-64 flex-1">
                    <BaseInput v-model="draft.title" type="text" required />
                </FormField>
                <FormField label="Eksekusi">
                    <DateInput v-model="draft.exec_date" class="w-40" />
                </FormField>
                <FormField label="Prioritas">
                    <SelectMenu v-model="draft.priority" :options="priorityOptions" />
                </FormField>
                <label class="flex min-h-11 items-center gap-2 text-sm font-medium text-zinc-700 dark:text-zinc-300">
                    <input v-model="draft.is_adhoc" type="checkbox" />
                    Adhoc
                </label>
                <button type="submit" class="ui-btn ui-btn-primary">Tambah</button>
            </form>
        </div>

        <div class="ui-card overflow-hidden">
            <h2 class="px-3 pt-5 pb-2 text-lg font-semibold text-zinc-900 dark:text-zinc-100">Selesai tak terencana</h2>
            <table class="w-full text-sm">
                <thead class="ui-thead">
                    <tr>
                        <th class="px-3 py-2.5">Task ID</th>
                        <th class="px-3 py-2.5">Judul</th>
                        <th class="px-3 py-2.5">Produk</th>
                        <th class="px-3 py-2.5">Selesai</th>
                    </tr>
                </thead>
                <tbody class="divide-y divide-zinc-100 dark:divide-zinc-800">
                    <tr v-for="task in unplanned_done" :key="task.external_id">
                        <td class="px-3 py-2.5 font-mono text-zinc-700 dark:text-zinc-300">{{ task.external_id }}</td>
                        <td class="px-3 py-2.5 text-zinc-900 dark:text-zinc-100">{{ task.title }}</td>
                        <td class="px-3 py-2.5 font-mono text-zinc-700 dark:text-zinc-300">{{ task.product_code }}</td>
                        <td class="px-3 py-2.5 text-zinc-500">{{ task.done_date }}</td>
                    </tr>
                    <tr v-if="unplanned_done.length === 0">
                        <td colspan="4" class="px-2 py-6 text-center text-sm text-zinc-500">
                            Tidak ada pekerjaan selesai di luar rencana minggu ini.
                        </td>
                    </tr>
                </tbody>
            </table>
        </div>
    </div>
</template>
