<script setup lang="ts">
import { computed, reactive, ref } from 'vue';
import { router } from '@inertiajs/vue3';

import {
    type SupportRow,
    type EmployeeOption,
    type ProductOption,
    supportStatusLabel,
    supportStatusClass,
    sourceLabel,
    todayIso,
} from '@/components/supports/support';
import DateInput from '@/components/ui/DateInput.vue';
import SelectMenu from '@/components/ui/SelectMenu.vue';
import BaseDialog from '@/components/ui/BaseDialog.vue';
import FormField from '@/components/ui/FormField.vue';
import BaseInput from '@/components/ui/BaseInput.vue';
import BaseTextarea from '@/components/ui/BaseTextarea.vue';

interface EmployeeOptionLocal {
    id: number;
    name: string;
}

interface ProductOptionLocal {
    code: string;
    name: string;
}

interface ModuleOptionLocal {
    code: string;
    name: string;
}

const props = defineProps<{
    captures: SupportRow[];
    total: number;
    page: number;
    page_size: number;
    employee_id: number;
    can_view_team: boolean;
    employees: EmployeeOptionLocal[];
    products: ProductOptionLocal[];
    modulesByProduct: Record<string, ModuleOptionLocal[]>;
    status_filter: string;
    statuses: string[];
    sources: string[];
}>();

const errors = reactive<Record<string, string[]>>({});
const processing = ref(false);
const showModal = ref(false);

const form = reactive({
    product_code: '',
    module_code: '',
    problem: '',
    source: 'chat_group',
    hours: '1.00',
    work_date: todayIso(),
    reported_by: '',
    existing_task_id: '',
});

const availableModules = computed(() => props.modulesByProduct[form.product_code] ?? []);

function clearErrors() {
    for (const key of Object.keys(errors)) delete errors[key];
}

function openModal() {
    clearErrors();
    form.product_code = '';
    form.module_code = '';
    form.problem = '';
    form.source = 'chat_group';
    form.hours = '1.00';
    form.work_date = todayIso();
    form.reported_by = '';
    form.existing_task_id = '';
    showModal.value = true;
}

function closeModal() {
    showModal.value = false;
}

function submit() {
    if (processing.value) return;

    router.post(
        '/supports',
        {
            product_code: form.product_code,
            module_code: form.module_code,
            problem: form.problem,
            source: form.source,
            hours: form.hours,
            work_date: form.work_date,
            reported_by: form.reported_by,
            existing_task_id: form.existing_task_id,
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

function productLabel(code: string): string {
    const product = props.products.find((p) => p.code === code);
    return product ? `${product.code} · ${product.name}` : code;
}

function employeeName(id: number): string {
    return props.employees.find((e) => e.id === id)?.name ?? `#${id}`;
}

function visit(overrides: Record<string, string>) {
    router.get(
        '/supports',
        {
            ...(props.status_filter ? { status: props.status_filter } : {}),
            ...(props.can_view_team ? { employee: String(props.employee_id) } : {}),
            ...overrides,
        },
        { preserveScroll: true, preserveState: false },
    );
}

function filterStatus(value: string) {
    visit({ status: value, page: '1' });
}

function filterEmployee(value: string) {
    visit({ employee: value, page: '1' });
}

function changePage(page: number) {
    visit({ page: String(page) });
}

function formatDate(dateStr: string): string {
    return dateStr;
}

function statusBadgeClass(status: string): string {
    return `inline-flex items-center rounded-full px-2 py-0.5 text-[11px] font-medium ${supportStatusClass(status)}`;
}

const totalPages = computed(() => Math.ceil(props.total / props.page_size) || 1);

const statusOptions = computed(() => [
    { value: '', label: 'Semua status' },
    ...props.statuses.map((status) => ({ value: status, label: supportStatusLabel(status) })),
]);
const employeeOptions = computed(() =>
    props.employees.map((employee) => ({ value: String(employee.id), label: employee.name })),
);
const productOptions = computed(() =>
    props.products.map((product) => ({ value: product.code, label: `${product.code} · ${product.name}` })),
);
const moduleOptions = computed(() =>
    availableModules.value.map((mod) => ({ value: mod.code, label: `${mod.code} · ${mod.name}` })),
);
const sourceOptions = [
    { value: 'chat_group', label: 'Chat Group' },
    { value: 'pm', label: 'PM' },
    { value: 'qa', label: 'QA' },
    { value: 'client', label: 'Client' },
];
</script>

<template>
    <div class="flex flex-col gap-4">
        <div class="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
            <div>
                <h1 class="text-2xl font-semibold text-zinc-900 dark:text-zinc-100">Support</h1>
                <p class="text-sm text-zinc-500 dark:text-zinc-400">{{ captures.length }} dari {{ total }} catatan</p>
            </div>

            <div class="flex flex-wrap items-center gap-2">
                <SelectMenu
                    :model-value="status_filter"
                    @update:model-value="filterStatus"
                    :options="statusOptions"
                    variant="filter"
                />

                <SelectMenu
                    v-if="can_view_team"
                    :model-value="String(employee_id)"
                    @update:model-value="filterEmployee"
                    :options="employeeOptions"
                    variant="filter"
                />

                <button type="button" class="ui-btn ui-btn-primary" @click="openModal">Catat Support</button>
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
                            <th class="px-4 py-3">Tanggal</th>
                            <th class="px-4 py-3">Produk</th>
                            <th class="px-4 py-3">Sumber</th>
                            <th class="px-4 py-3">Jam</th>
                            <th class="px-4 py-3">Masalah</th>
                            <th v-if="can_view_team" class="px-4 py-3">Karyawan</th>
                            <th class="px-4 py-3">Status</th>
                            <th class="px-4 py-3">Task</th>
                            <th class="whitespace-nowrap px-4 py-3">Aksi</th>
                        </tr>
                    </thead>
                    <tbody class="divide-y divide-zinc-100 dark:divide-zinc-800">
                        <tr
                            v-for="capture in captures"
                            :key="capture.id"
                            class="hover:bg-zinc-50 dark:hover:bg-zinc-800/50"
                        >
                            <td class="whitespace-nowrap px-4 py-3 text-zinc-600 dark:text-zinc-400">
                                {{ formatDate(capture.work_date) }}
                            </td>
                            <td class="px-4 py-3">
                                <div class="font-mono text-zinc-700 dark:text-zinc-300">{{ capture.product_code }}</div>
                                <div v-if="capture.product_name" class="text-[11px] text-zinc-500">
                                    {{ capture.product_name }}
                                </div>
                                <div v-if="capture.module_code" class="text-[11px] text-zinc-500">
                                    Modul: {{ capture.module_code }}
                                </div>
                            </td>
                            <td class="whitespace-nowrap px-4 py-3 text-zinc-600 dark:text-zinc-400">
                                {{ sourceLabel(capture.source) }}
                            </td>
                            <td class="whitespace-nowrap px-4 py-3 text-zinc-600 dark:text-zinc-400">
                                {{ Number(capture.hours) }} jam
                            </td>
                            <td
                                class="max-w-[20rem] px-4 py-3 text-zinc-700 dark:text-zinc-300 line-clamp-2"
                                :title="capture.problem"
                            >
                                {{ capture.problem }}
                            </td>
                            <td
                                v-if="can_view_team"
                                class="whitespace-nowrap px-4 py-3 text-zinc-600 dark:text-zinc-400"
                            >
                                {{ employeeName(capture.employee_id) }}
                            </td>
                            <td class="px-4 py-3">
                                <span :class="statusBadgeClass(capture.status)">{{
                                    supportStatusLabel(capture.status)
                                }}</span>
                                <p v-if="capture.last_error" class="mt-1 text-[11px] text-red-600 dark:text-red-400">
                                    {{ capture.last_error }}
                                </p>
                            </td>
                            <td class="px-4 py-3">
                                <div v-if="capture.task_external_id" class="flex flex-col gap-0.5">
                                    <a
                                        :href="`https://taskmanager.apps.sismedika.com/tasks/${capture.task_external_id}`"
                                        target="_blank"
                                        rel="noopener noreferrer"
                                        class="font-mono text-[11px] text-indigo-600 hover:text-indigo-800 underline"
                                    >
                                        {{ capture.task_external_id }}
                                    </a>
                                    <span v-if="capture.task_title" class="text-[11px] text-zinc-500 line-clamp-1">{{
                                        capture.task_title
                                    }}</span>
                                </div>
                                <span v-else class="text-zinc-400 text-[11px]">—</span>
                            </td>
                            <td class="whitespace-nowrap px-4 py-3 text-right">
                                <button
                                    type="button"
                                    class="ui-btn ui-btn-sm ui-btn-secondary"
                                    @click="$page.url = `/supports/${capture.id}`"
                                >
                                    Detail
                                </button>
                            </td>
                        </tr>
                        <tr v-if="captures.length === 0">
                            <td :colspan="can_view_team ? 9 : 8" class="px-2 py-8 text-center text-sm text-zinc-500">
                                Belum ada catatan support untuk filter ini.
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

        <!-- Modal -->
        <BaseDialog :open="showModal" title="Catat Support" size="lg" @close="closeModal">
            <form class="space-y-4" @submit.prevent="submit">
                <p v-for="(messages, field) in errors" :key="field" class="text-sm text-red-600 dark:text-red-400">
                    {{ messages[0] }}
                </p>

                <FormField label="Produk" required :error="errors.product_code">
                    <SelectMenu
                        v-model="form.product_code"
                        required
                        @update:model-value="form.module_code = ''"
                        :options="productOptions"
                        placeholder="Pilih produk"
                    />
                </FormField>

                <FormField label="Modul" required :error="errors.module_code">
                    <SelectMenu
                        v-model="form.module_code"
                        required
                        :disabled="!form.product_code"
                        :options="moduleOptions"
                        :placeholder="form.product_code ? 'Pilih modul' : 'Pilih produk dulu'"
                    />
                </FormField>

                <FormField label="Masalah" required :error="errors.problem">
                    <BaseTextarea
                        v-model="form.problem"
                        rows="3"
                        required
                        minlength="3"
                        maxlength="5000"
                        placeholder="Deskripsi masalah yang dihadapi..."
                    />
                </FormField>

                <FormField label="Sumber" required :error="errors.source">
                    <SelectMenu v-model="form.source" required :options="sourceOptions" />
                </FormField>

                <div class="flex flex-col gap-4 sm:flex-row sm:gap-2">
                    <FormField
                        label="Jam pengerjaan"
                        required
                        hint="Durasi waktu pengerjaan support ini (dikirim sebagai worklog ke TaskMgr)."
                        :error="errors.hours"
                        class="flex-1"
                    >
                        <BaseInput v-model="form.hours" type="number" min="0.01" max="24" step="0.01" required />
                    </FormField>

                    <FormField label="Tanggal" required :error="errors.work_date">
                        <DateInput v-model="form.work_date" required />
                    </FormField>
                </div>

                <FormField label="Dilaporkan oleh (opsional)" :error="errors.reported_by">
                    <BaseInput v-model="form.reported_by" type="text" maxlength="200" placeholder="Nama pelapor" />
                </FormField>

                <FormField label="ID Task existing (opsional)" :error="errors.existing_task_id">
                    <BaseInput
                        v-model="form.existing_task_id"
                        type="text"
                        maxlength="100"
                        placeholder="Jika sudah ada task di TaskMgr, isi ID-nya di sini"
                    />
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
