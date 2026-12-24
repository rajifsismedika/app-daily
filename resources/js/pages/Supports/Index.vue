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

function filterStatus(event: Event) {
    visit({ status: (event.target as HTMLSelectElement).value, page: '1' });
}

function filterEmployee(event: Event) {
    visit({ employee: (event.target as HTMLSelectElement).value, page: '1' });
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
</script>

<template>
    <div class="flex flex-col gap-4">
        <div class="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
            <div>
                <h1 class="text-2xl font-semibold text-zinc-900 dark:text-zinc-100">Support</h1>
                <p class="text-sm text-zinc-500 dark:text-zinc-400">{{ captures.length }} dari {{ total }} catatan</p>
            </div>

            <div class="flex flex-wrap items-center gap-2">
                <select
                    :value="status_filter"
                    class="rounded border border-zinc-300 bg-white px-2 py-1.5 text-sm dark:border-zinc-700 dark:bg-zinc-900"
                    @change="filterStatus"
                >
                    <option value="">Semua status</option>
                    <option v-for="status in statuses" :key="status" :value="status">
                        {{ supportStatusLabel(status) }}
                    </option>
                </select>

                <select
                    v-if="can_view_team"
                    :value="String(employee_id)"
                    class="rounded border border-zinc-300 bg-white px-2 py-1.5 text-sm dark:border-zinc-700 dark:bg-zinc-900"
                    @change="filterEmployee"
                >
                    <option v-for="employee in employees" :key="employee.id" :value="String(employee.id)">
                        {{ employee.name }}
                    </option>
                </select>

                <button
                    type="button"
                    class="rounded-md bg-indigo-600 px-3 py-1.5 text-sm font-semibold text-white shadow-sm hover:bg-indigo-500"
                    @click="openModal"
                >
                    Catat Support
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
                            <th class="px-2 py-1.5">Tanggal</th>
                            <th class="px-2 py-1.5">Produk</th>
                            <th class="px-2 py-1.5">Sumber</th>
                            <th class="px-2 py-1.5">Jam</th>
                            <th class="px-2 py-1.5">Masalah</th>
                            <th v-if="can_view_team" class="px-2 py-1.5">Karyawan</th>
                            <th class="px-2 py-1.5">Status</th>
                            <th class="px-2 py-1.5">Task</th>
                            <th class="whitespace-nowrap px-2 py-1.5">Aksi</th>
                        </tr>
                    </thead>
                    <tbody class="divide-y divide-zinc-200 dark:divide-zinc-800">
                        <tr
                            v-for="capture in captures"
                            :key="capture.id"
                            class="hover:bg-zinc-50 dark:hover:bg-zinc-800/50"
                        >
                            <td class="whitespace-nowrap px-2 py-1.5 text-zinc-600 dark:text-zinc-400">
                                {{ formatDate(capture.work_date) }}
                            </td>
                            <td class="px-2 py-1.5">
                                <div class="font-mono text-zinc-700 dark:text-zinc-300">{{ capture.product_code }}</div>
                                <div v-if="capture.product_name" class="text-[11px] text-zinc-500">
                                    {{ capture.product_name }}
                                </div>
                                <div v-if="capture.module_code" class="text-[11px] text-zinc-500">
                                    Modul: {{ capture.module_code }}
                                </div>
                            </td>
                            <td class="whitespace-nowrap px-2 py-1.5 text-zinc-600 dark:text-zinc-400">
                                {{ sourceLabel(capture.source) }}
                            </td>
                            <td class="whitespace-nowrap px-2 py-1.5 text-zinc-600 dark:text-zinc-400">
                                {{ Number(capture.hours) }} jam
                            </td>
                            <td
                                class="max-w-[20rem] px-2 py-1.5 text-zinc-700 dark:text-zinc-300 line-clamp-2"
                                :title="capture.problem"
                            >
                                {{ capture.problem }}
                            </td>
                            <td
                                v-if="can_view_team"
                                class="whitespace-nowrap px-2 py-1.5 text-zinc-600 dark:text-zinc-400"
                            >
                                {{ employeeName(capture.employee_id) }}
                            </td>
                            <td class="px-2 py-1.5">
                                <span :class="statusBadgeClass(capture.status)">{{
                                    supportStatusLabel(capture.status)
                                }}</span>
                                <p v-if="capture.last_error" class="mt-1 text-[11px] text-red-600 dark:text-red-400">
                                    {{ capture.last_error }}
                                </p>
                            </td>
                            <td class="px-2 py-1.5">
                                <div v-if="capture.task_external_id" class="flex flex-col gap-0.5">
                                    <a
                                        :href="`https://taskmanager.apps.sismedika.com/tasks/${capture.task_external_id}`"
                                        target="_blank"
                                        rel="noopener noreferrer"
                                        class="font-mono text-[11px] text-indigo-600 hover:text-indigo-900 underline"
                                    >
                                        {{ capture.task_external_id }}
                                    </a>
                                    <span v-if="capture.task_title" class="text-[11px] text-zinc-500 line-clamp-1">{{
                                        capture.task_title
                                    }}</span>
                                </div>
                                <span v-else class="text-zinc-400 text-[11px]">—</span>
                            </td>
                            <td class="whitespace-nowrap px-2 py-1.5 text-right">
                                <button
                                    type="button"
                                    class="rounded border border-zinc-300 px-2 py-0.5 text-[11px] hover:bg-zinc-50 dark:border-zinc-700 dark:hover:bg-zinc-800"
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

        <!-- Modal -->
        <Teleport to="body">
            <div v-if="showModal" class="fixed inset-0 z-50 overflow-y-auto">
                <div class="flex min-h-full items-center justify-center p-4">
                    <div class="fixed inset-0 bg-black/50 transition-opacity" @click="closeModal" />
                    <div class="relative w-full max-w-2xl rounded-lg bg-white shadow-xl dark:bg-zinc-900">
                        <div
                            class="flex items-center justify-between border-b border-zinc-200 px-4 py-3 dark:border-zinc-800"
                        >
                            <h2 class="text-lg font-semibold text-zinc-900 dark:text-zinc-100">Catat Support</h2>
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
                                Produk <span class="text-red-500">*</span>
                                <select
                                    v-model="form.product_code"
                                    required
                                    class="rounded border border-zinc-300 bg-white px-2 py-1.5 text-sm dark:border-zinc-700 dark:bg-zinc-800 dark:text-zinc-100"
                                    @change="form.module_code = ''"
                                >
                                    <option value="" disabled>Pilih produk</option>
                                    <option v-for="product in products" :key="product.code" :value="product.code">
                                        {{ product.code }} · {{ product.name }}
                                    </option>
                                </select>
                                <span v-if="errors.product_code" class="text-red-600 dark:text-red-400">{{
                                    errors.product_code[0]
                                }}</span>
                            </label>

                            <label class="flex flex-col gap-1 text-xs text-zinc-500 dark:text-zinc-400">
                                Modul <span class="text-red-500">*</span>
                                <select
                                    v-model="form.module_code"
                                    required
                                    :disabled="!form.product_code"
                                    class="rounded border border-zinc-300 bg-white px-2 py-1.5 text-sm disabled:cursor-not-allowed disabled:bg-zinc-100 dark:border-zinc-700 dark:bg-zinc-800 dark:text-zinc-100 dark:disabled:bg-zinc-800/50"
                                >
                                    <option value="" disabled>
                                        {{ form.product_code ? 'Pilih modul' : 'Pilih produk dulu' }}
                                    </option>
                                    <option v-for="mod in availableModules" :key="mod.code" :value="mod.code">
                                        {{ mod.code }} · {{ mod.name }}
                                    </option>
                                </select>
                                <span v-if="errors.module_code" class="text-red-600 dark:text-red-400">{{
                                    errors.module_code[0]
                                }}</span>
                            </label>

                            <label class="flex flex-col gap-1 text-xs text-zinc-500 dark:text-zinc-400">
                                Masalah <span class="text-red-500">*</span>
                                <textarea
                                    v-model="form.problem"
                                    rows="3"
                                    required
                                    minlength="3"
                                    maxlength="5000"
                                    class="rounded border border-zinc-300 bg-white px-2 py-1.5 text-sm dark:border-zinc-700 dark:bg-zinc-800 dark:text-zinc-100"
                                    placeholder="Deskripsi masalah yang dihadapi..."
                                />
                                <span v-if="errors.problem" class="text-red-600 dark:text-red-400">{{
                                    errors.problem[0]
                                }}</span>
                            </label>

                            <label class="flex flex-col gap-1 text-xs text-zinc-500 dark:text-zinc-400">
                                Sumber <span class="text-red-500">*</span>
                                <select
                                    v-model="form.source"
                                    required
                                    class="rounded border border-zinc-300 bg-white px-2 py-1.5 text-sm dark:border-zinc-700 dark:bg-zinc-800 dark:text-zinc-100"
                                >
                                    <option value="chat_group">Chat Group</option>
                                    <option value="pm">PM</option>
                                    <option value="qa">QA</option>
                                    <option value="client">Client</option>
                                </select>
                                <span v-if="errors.source" class="text-red-600 dark:text-red-400">{{
                                    errors.source[0]
                                }}</span>
                            </label>

                            <div class="flex gap-2">
                                <label class="flex flex-1 flex-col gap-1 text-xs text-zinc-500 dark:text-zinc-400">
                                    Jam pengerjaan <span class="text-red-500">*</span>
                                    <input
                                        v-model="form.hours"
                                        type="number"
                                        min="0.01"
                                        max="24"
                                        step="0.01"
                                        required
                                        class="rounded border border-zinc-300 bg-white px-2 py-1.5 text-sm dark:border-zinc-700 dark:bg-zinc-800 dark:text-zinc-100"
                                    />
                                    <span class="text-[11px] text-zinc-500 dark:text-zinc-400">
                                        Durasi waktu pengerjaan support ini (dikirim sebagai worklog ke TaskMgr).
                                    </span>
                                    <span v-if="errors.hours" class="text-red-600 dark:text-red-400">{{
                                        errors.hours[0]
                                    }}</span>
                                </label>

                                <label class="flex flex-col gap-1 text-xs text-zinc-500 dark:text-zinc-400">
                                    Tanggal <span class="text-red-500">*</span>
                                    <input
                                        v-model="form.work_date"
                                        type="date"
                                        required
                                        class="rounded border border-zinc-300 bg-white px-2 py-1.5 text-sm dark:border-zinc-700 dark:bg-zinc-800 dark:text-zinc-100"
                                    />
                                    <span v-if="errors.work_date" class="text-red-600 dark:text-red-400">{{
                                        errors.work_date[0]
                                    }}</span>
                                </label>
                            </div>

                            <label class="flex flex-col gap-1 text-xs text-zinc-500 dark:text-zinc-400">
                                Dilaporkan oleh (opsional)
                                <input
                                    v-model="form.reported_by"
                                    type="text"
                                    maxlength="200"
                                    class="rounded border border-zinc-300 bg-white px-2 py-1.5 text-sm dark:border-zinc-700 dark:bg-zinc-800 dark:text-zinc-100"
                                    placeholder="Nama pelapor"
                                />
                                <span v-if="errors.reported_by" class="text-red-600 dark:text-red-400">{{
                                    errors.reported_by[0]
                                }}</span>
                            </label>

                            <label class="flex flex-col gap-1 text-xs text-zinc-500 dark:text-zinc-400">
                                ID Task existing (opsional)
                                <input
                                    v-model="form.existing_task_id"
                                    type="text"
                                    maxlength="100"
                                    class="rounded border border-zinc-300 bg-white px-2 py-1.5 text-sm dark:border-zinc-700 dark:bg-zinc-800 dark:text-zinc-100"
                                    placeholder="Jika sudah ada task di TaskMgr, isi ID-nya di sini"
                                />
                                <span v-if="errors.existing_task_id" class="text-red-600 dark:text-red-400">{{
                                    errors.existing_task_id[0]
                                }}</span>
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
