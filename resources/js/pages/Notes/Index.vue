<script setup lang="ts">
import { computed, reactive, ref } from 'vue';
import { router } from '@inertiajs/vue3';

import ScopeToggle from '@/components/ui/ScopeToggle.vue';

interface NoteRow {
    id: number;
    employee_id: number;
    employee_name: string;
    kind: string;
    title: string;
    detail: string;
    occurred_at: string;
    status: string;
    created_at: string;
}

interface EmployeeOption {
    id: number;
    name: string;
}

const props = defineProps<{
    scope: string;
    team_size: number;
    notes: NoteRow[];
    total: number;
    page: number;
    page_size: number;
    employee_id: number;
    status_filter: string;
    kind_filter: string;
    statuses: string[];
    kinds: string[];
    employees: EmployeeOption[];
    can_manage: boolean;
}>();

const errors = reactive<Record<string, string[]>>({});
const processing = ref(false);
const showModal = ref(false);

const form = reactive({
    kind: '',
    title: '',
    detail: '',
    occurred_at: new Date().toISOString().split('T')[0],
});

function clearErrors() {
    for (const key of Object.keys(errors)) delete errors[key];
}

function openModal() {
    clearErrors();
    form.kind = '';
    form.title = '';
    form.detail = '';
    form.occurred_at = new Date().toISOString().split('T')[0];
    showModal.value = true;
}

function closeModal() {
    showModal.value = false;
}

function submit() {
    if (processing.value) return;

    router.post(
        '/notes',
        {
            kind: form.kind,
            title: form.title,
            detail: form.detail,
            occurred_at: form.occurred_at,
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

function kindLabel(kind: string): string {
    const labels: Record<string, string> = {
        training: 'Training',
        documentation: 'Dokumentasi',
        sharing: 'Sharing',
        code_review: 'Code Review',
        process_improvement: 'Process Improvement',
    };
    return labels[kind] ?? kind;
}

function statusLabel(status: string): string {
    const labels: Record<string, string> = {
        draft: 'Draft',
        submitted: 'Submitted',
        verified: 'Verified',
        rejected: 'Rejected',
    };
    return labels[status] ?? status;
}

function statusBadgeClass(status: string): string {
    const classes: Record<string, string> = {
        draft: 'bg-zinc-100 text-zinc-700 dark:bg-zinc-800 dark:text-zinc-300',
        submitted: 'bg-blue-100 text-blue-800 dark:bg-blue-900/40 dark:text-blue-300',
        verified: 'bg-emerald-100 text-emerald-800 dark:bg-emerald-900/40 dark:text-emerald-300',
        rejected: 'bg-red-100 text-red-800 dark:bg-red-900/40 dark:text-red-300',
    };
    return `inline-flex items-center rounded-full px-2 py-0.5 text-[11px] font-medium ${classes[status] ?? 'bg-zinc-100 text-zinc-700'}`;
}

function formatDate(dateStr: string): string {
    return dateStr;
}

function visit(overrides: Record<string, string>) {
    router.get(
        '/notes',
        {
            ...(props.status_filter ? { status: props.status_filter } : {}),
            ...(props.kind_filter ? { kind: props.kind_filter } : {}),
            ...(props.scope === 'all' ? { scope: 'all' } : {}),
            ...(props.can_manage && props.employee_id ? { employee_id: String(props.employee_id) } : {}),
            ...overrides,
        },
        { preserveScroll: true, preserveState: false },
    );
}

function filterStatus(event: Event) {
    visit({ status: (event.target as HTMLSelectElement).value, page: '1' });
}

function filterKind(event: Event) {
    visit({ kind: (event.target as HTMLSelectElement).value, page: '1' });
}

function filterEmployee(event: Event) {
    visit({ employee_id: (event.target as HTMLSelectElement).value, page: '1' });
}

function changePage(page: number) {
    visit({ page: String(page) });
}

function goToDetail(id: number) {
    router.visit(`/notes/${id}`);
}

const totalPages = computed(() => Math.ceil(props.total / props.page_size) || 1);
</script>

<template>
    <div class="flex flex-col gap-4">
        <ScopeToggle v-if="can_manage" :scope="scope" :team-size="team_size" />

        <div class="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
            <div>
                <h1 class="text-2xl font-semibold text-zinc-900 dark:text-zinc-100">Catatan</h1>
                <p class="text-sm text-zinc-500 dark:text-zinc-400">{{ notes.length }} dari {{ total }} catatan</p>
            </div>

            <div class="flex flex-wrap items-center gap-2">
                <select
                    :value="status_filter"
                    class="rounded border border-zinc-300 bg-white px-2 py-1.5 text-sm dark:border-zinc-700 dark:bg-zinc-900"
                    @change="filterStatus"
                >
                    <option value="">Semua status</option>
                    <option v-for="status in statuses" :key="status" :value="status">
                        {{ statusLabel(status) }}
                    </option>
                </select>

                <select
                    :value="kind_filter"
                    class="rounded border border-zinc-300 bg-white px-2 py-1.5 text-sm dark:border-zinc-700 dark:bg-zinc-900"
                    @change="filterKind"
                >
                    <option value="">Semua jenis</option>
                    <option v-for="kind in kinds" :key="kind" :value="kind">
                        {{ kindLabel(kind) }}
                    </option>
                </select>

                <select
                    v-if="can_manage"
                    :value="String(employee_id)"
                    class="rounded border border-zinc-300 bg-white px-2 py-1.5 text-sm dark:border-zinc-700 dark:bg-zinc-900"
                    @change="filterEmployee"
                >
                    <option value="0">Semua karyawan</option>
                    <option v-for="employee in employees" :key="employee.id" :value="String(employee.id)">
                        {{ employee.name }}
                    </option>
                </select>

                <button
                    type="button"
                    class="rounded-md bg-indigo-600 px-3 py-1.5 text-sm font-semibold text-white shadow-sm hover:bg-indigo-500"
                    @click="openModal"
                >
                    Tambah Catatan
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
                            <th class="px-2 py-1.5">Jenis</th>
                            <th class="px-2 py-1.5">Judul</th>
                            <th class="px-2 py-1.5">Detail</th>
                            <th v-if="can_manage" class="px-2 py-1.5">Karyawan</th>
                            <th class="px-2 py-1.5">Status</th>
                            <th class="whitespace-nowrap px-2 py-1.5">Aksi</th>
                        </tr>
                    </thead>
                    <tbody class="divide-y divide-zinc-200 dark:divide-zinc-800">
                        <tr v-for="note in notes" :key="note.id" class="hover:bg-zinc-50 dark:hover:bg-zinc-800/50">
                            <td class="whitespace-nowrap px-2 py-1.5 text-zinc-600 dark:text-zinc-400">
                                {{ formatDate(note.occurred_at) }}
                            </td>
                            <td class="px-2 py-1.5">
                                <span
                                    class="inline-flex items-center rounded-full px-1.5 py-0.5 text-[10px] font-medium bg-zinc-100 text-zinc-700 dark:bg-zinc-800 dark:text-zinc-300"
                                >
                                    {{ kindLabel(note.kind) }}
                                </span>
                            </td>
                            <td
                                class="px-2 py-1.5 font-medium text-zinc-900 dark:text-zinc-100 max-w-[12rem] truncate"
                                :title="note.title"
                            >
                                {{ note.title }}
                            </td>
                            <td
                                class="max-w-[20rem] px-2 py-1.5 text-zinc-700 dark:text-zinc-300 line-clamp-2"
                                :title="note.detail"
                            >
                                {{ note.detail }}
                            </td>
                            <td
                                v-if="can_manage"
                                class="whitespace-nowrap px-2 py-1.5 text-zinc-600 dark:text-zinc-400"
                            >
                                {{ note.employee_name }}
                            </td>
                            <td class="px-2 py-1.5">
                                <span :class="statusBadgeClass(note.status)">{{ statusLabel(note.status) }}</span>
                            </td>
                            <td class="whitespace-nowrap px-2 py-1.5 text-right">
                                <button
                                    type="button"
                                    class="rounded border border-zinc-300 px-2 py-0.5 text-[11px] hover:bg-zinc-50 dark:border-zinc-700 dark:hover:bg-zinc-800"
                                    @click="goToDetail(note.id)"
                                >
                                    Detail
                                </button>
                            </td>
                        </tr>
                        <tr v-if="notes.length === 0">
                            <td :colspan="can_manage ? 7 : 6" class="px-2 py-8 text-center text-sm text-zinc-500">
                                Belum ada catatan untuk filter ini.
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

        <!-- Modal Create -->
        <Teleport to="body">
            <div v-if="showModal" class="fixed inset-0 z-50 overflow-y-auto">
                <div class="flex min-h-full items-center justify-center p-4">
                    <div class="fixed inset-0 bg-black/50 transition-opacity" @click="closeModal" />
                    <div class="relative w-full max-w-2xl rounded-lg bg-white shadow-xl dark:bg-zinc-900">
                        <div
                            class="flex items-center justify-between border-b border-zinc-200 px-4 py-3 dark:border-zinc-800"
                        >
                            <h2 class="text-lg font-semibold text-zinc-900 dark:text-zinc-100">Tambah Catatan</h2>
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
                                Jenis <span class="text-red-500">*</span>
                                <select
                                    v-model="form.kind"
                                    required
                                    class="rounded border border-zinc-300 bg-white px-2 py-1.5 text-sm dark:border-zinc-700 dark:bg-zinc-800 dark:text-zinc-100"
                                >
                                    <option value="" disabled>Pilih jenis</option>
                                    <option v-for="kind in props.kinds" :key="kind" :value="kind">
                                        {{ kindLabel(kind) }}
                                    </option>
                                </select>
                                <span v-if="errors.kind" class="text-red-600 dark:text-red-400">{{
                                    errors.kind[0]
                                }}</span>
                            </label>

                            <label class="flex flex-col gap-1 text-xs text-zinc-500 dark:text-zinc-400">
                                Judul <span class="text-red-500">*</span>
                                <input
                                    v-model="form.title"
                                    type="text"
                                    required
                                    maxlength="200"
                                    class="rounded border border-zinc-300 bg-white px-2 py-1.5 text-sm dark:border-zinc-700 dark:bg-zinc-800 dark:text-zinc-100"
                                    placeholder="Judul singkat catatan"
                                />
                                <span v-if="errors.title" class="text-red-600 dark:text-red-400">{{
                                    errors.title[0]
                                }}</span>
                            </label>

                            <label class="flex flex-col gap-1 text-xs text-zinc-500 dark:text-zinc-400">
                                Detail <span class="text-red-500">*</span>
                                <textarea
                                    v-model="form.detail"
                                    rows="4"
                                    required
                                    minlength="3"
                                    maxlength="5000"
                                    class="rounded border border-zinc-300 bg-white px-2 py-1.5 text-sm dark:border-zinc-700 dark:bg-zinc-800 dark:text-zinc-100"
                                    placeholder="Deskripsi lengkap kegiatan..."
                                />
                                <span v-if="errors.detail" class="text-red-600 dark:text-red-400">{{
                                    errors.detail[0]
                                }}</span>
                            </label>

                            <label class="flex flex-col gap-1 text-xs text-zinc-500 dark:text-zinc-400">
                                Tanggal <span class="text-red-500">*</span>
                                <input
                                    v-model="form.occurred_at"
                                    type="date"
                                    required
                                    class="rounded border border-zinc-300 bg-white px-2 py-1.5 text-sm dark:border-zinc-700 dark:bg-zinc-800 dark:text-zinc-100"
                                />
                                <span v-if="errors.occurred_at" class="text-red-600 dark:text-red-400">{{
                                    errors.occurred_at[0]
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
