<script setup lang="ts">
import { computed, reactive, ref } from 'vue';
import { router } from '@inertiajs/vue3';

import TaskEstimatePanel from '@/components/tasks/TaskEstimatePanel.vue';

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

function changeWeek(event: Event) {
    const value = (event.target as HTMLInputElement).value;
    if (!value) return;
    router.get('/plans', query({ week: value }), { preserveScroll: true });
}

function changeEmployee(event: Event) {
    const value = (event.target as HTMLSelectElement).value;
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
</script>

<template>
    <div class="flex flex-col gap-4">
        <div class="flex flex-col gap-3 sm:flex-row sm:items-end sm:justify-between">
            <div>
                <h1 class="text-2xl font-semibold text-zinc-900 dark:text-zinc-100">Plan POA</h1>
                <p class="text-sm text-zinc-500 dark:text-zinc-400">
                    Minggu {{ week }} · {{ plan.length }} baris rencana · {{ unplanned_done.length }} selesai tak
                    terencana
                </p>
            </div>

            <div class="flex flex-wrap items-end gap-2">
                <label class="flex flex-col gap-1 text-xs text-zinc-500 dark:text-zinc-400">
                    Minggu
                    <input
                        :value="week"
                        type="date"
                        class="rounded border border-zinc-300 px-2 py-1 text-sm text-zinc-900 dark:border-zinc-700 dark:bg-zinc-800 dark:text-zinc-100"
                        @change="changeWeek"
                    />
                </label>

                <label v-if="can_manage" class="flex flex-col gap-1 text-xs text-zinc-500 dark:text-zinc-400">
                    Karyawan
                    <select
                        :value="String(employee_id)"
                        class="rounded border border-zinc-300 px-2 py-1 text-sm text-zinc-900 dark:border-zinc-700 dark:bg-zinc-800 dark:text-zinc-100"
                        @change="changeEmployee"
                    >
                        <option v-for="employee in employees" :key="employee.id" :value="String(employee.id)">
                            {{ employee.name }}
                        </option>
                    </select>
                </label>

                <button
                    type="button"
                    class="rounded-md border border-zinc-300 bg-white px-3 py-1.5 text-sm font-medium text-zinc-700 hover:bg-zinc-50 dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-300 dark:hover:bg-zinc-800"
                    @click="carryOver"
                >
                    Carry over dari minggu lalu
                </button>

                <a
                    :href="exportUrl"
                    class="rounded-md border border-zinc-300 bg-white px-3 py-1.5 text-sm font-medium text-zinc-700 hover:bg-zinc-50 dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-300 dark:hover:bg-zinc-800"
                >
                    Ekspor TSV
                </a>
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
                            <th class="px-2 py-1.5">Judul</th>
                            <th class="px-2 py-1.5">Produk</th>
                            <th class="px-2 py-1.5">Eksekusi</th>
                            <th class="px-2 py-1.5">Prioritas</th>
                            <th class="px-2 py-1.5">Status</th>
                            <th class="px-2 py-1.5">Estimasi</th>
                            <th class="px-2 py-1.5">Blocker</th>
                            <th class="px-2 py-1.5">Selesai</th>
                            <th class="px-2 py-1.5"></th>
                        </tr>
                    </thead>
                    <tbody class="divide-y divide-zinc-200 dark:divide-zinc-800">
                        <template v-for="row in plan" :key="row.id">
                            <tr class="hover:bg-zinc-50 dark:hover:bg-zinc-800/50">
                                <td class="max-w-xs px-2 py-1.5">
                                    <input
                                        v-if="editing === row.id"
                                        v-model="form.title"
                                        type="text"
                                        class="w-full rounded border border-zinc-300 px-2 py-1 text-sm dark:border-zinc-700 dark:bg-zinc-800"
                                    />
                                    <template v-else>
                                        <span class="text-zinc-900 dark:text-zinc-100">{{ row.title }}</span>
                                        <span
                                            v-if="row.carry_over"
                                            class="ml-1 inline-flex items-center rounded px-1.5 py-0.5 text-[10px] font-medium bg-amber-100 text-amber-800 dark:bg-amber-900/40 dark:text-amber-300"
                                            title="Dibawa dari minggu lalu"
                                        >
                                            carry over
                                        </span>
                                        <span
                                            v-if="row.is_adhoc"
                                            class="ml-1 inline-flex items-center rounded px-1.5 py-0.5 text-[10px] font-medium bg-purple-100 text-purple-800 dark:bg-purple-900/40 dark:text-purple-300"
                                        >
                                            adhoc
                                        </span>
                                    </template>
                                </td>
                                <td class="px-2 py-1.5">
                                    <select
                                        v-if="editing === row.id"
                                        v-model="form.product_code"
                                        class="rounded border border-zinc-300 px-2 py-1 text-sm dark:border-zinc-700 dark:bg-zinc-800"
                                    >
                                        <option v-for="product in products" :key="product.code" :value="product.code">
                                            {{ product.code }} · {{ product.name }}
                                        </option>
                                        <option
                                            v-if="!products.some((product) => product.code === row.product_code)"
                                            :value="row.product_code"
                                        >
                                            {{ row.product_code }}
                                        </option>
                                    </select>
                                    <span
                                        v-else
                                        class="font-mono text-zinc-700 dark:text-zinc-300"
                                        :title="productLabel(row.product_code)"
                                    >
                                        {{ row.product_code }}
                                    </span>
                                </td>
                                <td class="px-2 py-1.5">
                                    <input
                                        v-if="editing === row.id"
                                        v-model="form.exec_date"
                                        type="date"
                                        class="rounded border border-zinc-300 px-2 py-1 text-sm dark:border-zinc-700 dark:bg-zinc-800"
                                    />
                                    <span v-else class="text-zinc-500">{{ row.exec_date ?? '—' }}</span>
                                </td>
                                <td class="px-2 py-1.5">
                                    <select
                                        v-if="editing === row.id"
                                        v-model="form.priority"
                                        class="rounded border border-zinc-300 px-2 py-1 text-sm dark:border-zinc-700 dark:bg-zinc-800"
                                    >
                                        <option
                                            v-for="option in priorityOptions"
                                            :key="option.value"
                                            :value="option.value"
                                        >
                                            {{ option.label }}
                                        </option>
                                    </select>
                                    <span v-else class="text-zinc-700 dark:text-zinc-300">{{
                                        priorityLabel(row.priority)
                                    }}</span>
                                </td>
                                <td class="px-2 py-1.5">
                                    <select
                                        v-if="editing === row.id"
                                        v-model="form.status"
                                        class="rounded border border-zinc-300 px-2 py-1 text-sm dark:border-zinc-700 dark:bg-zinc-800"
                                    >
                                        <option
                                            v-for="option in statusOptions"
                                            :key="option.value"
                                            :value="option.value"
                                        >
                                            {{ option.label }}
                                        </option>
                                    </select>
                                    <span
                                        v-else
                                        class="inline-flex items-center rounded-full px-2 py-0.5 text-[11px] font-medium"
                                        :class="statusClass(row.status)"
                                    >
                                        {{ statusLabel(row.status) }}
                                    </span>
                                </td>
                                <td class="whitespace-nowrap px-2 py-1.5">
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
                                <td class="max-w-[14rem] px-2 py-1.5">
                                    <input
                                        v-if="editing === row.id"
                                        v-model="form.blocker"
                                        type="text"
                                        class="w-full rounded border border-zinc-300 px-2 py-1 text-sm dark:border-zinc-700 dark:bg-zinc-800"
                                    />
                                    <span v-else class="text-zinc-500">{{ row.blocker || '—' }}</span>
                                </td>
                                <td class="px-2 py-1.5">
                                    <input
                                        v-if="editing === row.id"
                                        v-model="form.done_date"
                                        type="date"
                                        class="rounded border border-zinc-300 px-2 py-1 text-sm dark:border-zinc-700 dark:bg-zinc-800"
                                    />
                                    <span v-else class="text-zinc-500">{{ row.done_date ?? '—' }}</span>
                                </td>
                                <td class="whitespace-nowrap px-2 py-1.5 text-right">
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
                                            class="mr-2 font-medium text-indigo-600 hover:text-indigo-900"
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

        <div class="rounded-lg border border-zinc-200 bg-white p-3 shadow-sm dark:border-zinc-800 dark:bg-zinc-900">
            <p class="mb-2 text-xs font-medium uppercase tracking-wide text-zinc-500">Tambah rencana</p>
            <form class="flex flex-wrap items-end gap-2" @submit.prevent="add">
                <label class="flex flex-col gap-1 text-xs text-zinc-500">
                    Produk
                    <select
                        v-model="draft.product_code"
                        required
                        class="min-w-40 rounded border border-zinc-300 px-2 py-1 text-sm text-zinc-900 dark:border-zinc-700 dark:bg-zinc-800 dark:text-zinc-100"
                    >
                        <option value="" disabled>Pilih produk</option>
                        <option v-for="product in products" :key="product.code" :value="product.code">
                            {{ product.code }} · {{ product.name }}
                        </option>
                    </select>
                </label>
                <label class="flex min-w-64 flex-1 flex-col gap-1 text-xs text-zinc-500">
                    Judul pekerjaan
                    <input
                        v-model="draft.title"
                        type="text"
                        required
                        class="rounded border border-zinc-300 px-2 py-1 text-sm text-zinc-900 dark:border-zinc-700 dark:bg-zinc-800 dark:text-zinc-100"
                    />
                </label>
                <label class="flex flex-col gap-1 text-xs text-zinc-500">
                    Eksekusi
                    <input
                        v-model="draft.exec_date"
                        type="date"
                        class="rounded border border-zinc-300 px-2 py-1 text-sm text-zinc-900 dark:border-zinc-700 dark:bg-zinc-800 dark:text-zinc-100"
                    />
                </label>
                <label class="flex flex-col gap-1 text-xs text-zinc-500">
                    Prioritas
                    <select
                        v-model="draft.priority"
                        class="rounded border border-zinc-300 px-2 py-1 text-sm text-zinc-900 dark:border-zinc-700 dark:bg-zinc-800 dark:text-zinc-100"
                    >
                        <option v-for="option in priorityOptions" :key="option.value" :value="option.value">
                            {{ option.label }}
                        </option>
                    </select>
                </label>
                <label class="flex items-center gap-1 text-xs text-zinc-500">
                    <input v-model="draft.is_adhoc" type="checkbox" />
                    Adhoc
                </label>
                <button
                    type="submit"
                    class="rounded-md bg-indigo-600 px-3 py-2 text-sm font-semibold text-white shadow-sm hover:bg-indigo-500"
                >
                    Tambah
                </button>
            </form>
        </div>

        <div
            class="overflow-hidden rounded-lg border border-zinc-200 bg-white shadow-sm dark:border-zinc-800 dark:bg-zinc-900"
        >
            <p
                class="border-b border-zinc-200 bg-zinc-50 px-3 py-2 text-xs font-medium uppercase tracking-wide text-zinc-500 dark:border-zinc-800 dark:bg-zinc-800"
            >
                Selesai tak terencana
            </p>
            <table class="w-full text-xs">
                <thead class="text-left font-medium uppercase tracking-wide text-zinc-500">
                    <tr>
                        <th class="px-2 py-1.5">Task ID</th>
                        <th class="px-2 py-1.5">Judul</th>
                        <th class="px-2 py-1.5">Produk</th>
                        <th class="px-2 py-1.5">Selesai</th>
                    </tr>
                </thead>
                <tbody class="divide-y divide-zinc-200 dark:divide-zinc-800">
                    <tr v-for="task in unplanned_done" :key="task.external_id">
                        <td class="px-2 py-1.5 font-mono text-zinc-700 dark:text-zinc-300">{{ task.external_id }}</td>
                        <td class="px-2 py-1.5 text-zinc-900 dark:text-zinc-100">{{ task.title }}</td>
                        <td class="px-2 py-1.5 font-mono text-zinc-700 dark:text-zinc-300">{{ task.product_code }}</td>
                        <td class="px-2 py-1.5 text-zinc-500">{{ task.done_date }}</td>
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
