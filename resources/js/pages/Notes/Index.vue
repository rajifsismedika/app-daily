<script setup lang="ts">
import { computed, reactive, ref } from 'vue';
import { router } from '@inertiajs/vue3';

import ScopeToggle from '@/components/ui/ScopeToggle.vue';
import DateInput from '@/components/ui/DateInput.vue';
import SelectMenu from '@/components/ui/SelectMenu.vue';
import BaseDialog from '@/components/ui/BaseDialog.vue';
import FormField from '@/components/ui/FormField.vue';
import BaseInput from '@/components/ui/BaseInput.vue';
import BaseTextarea from '@/components/ui/BaseTextarea.vue';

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

function filterStatus(value: string) {
    visit({ status: value, page: '1' });
}

function filterKind(value: string) {
    visit({ kind: value, page: '1' });
}

function filterEmployee(value: string) {
    visit({ employee_id: value, page: '1' });
}

function changePage(page: number) {
    visit({ page: String(page) });
}

function goToDetail(id: number) {
    router.visit(`/notes/${id}`);
}

const totalPages = computed(() => Math.ceil(props.total / props.page_size) || 1);

const statusOptions = computed(() => [
    { value: '', label: 'Semua status' },
    ...props.statuses.map((status) => ({ value: status, label: statusLabel(status) })),
]);
const kindOptions = computed(() => props.kinds.map((kind) => ({ value: kind, label: kindLabel(kind) })));
const kindFilterOptions = computed(() => [{ value: '', label: 'Semua jenis' }, ...kindOptions.value]);
const employeeOptions = computed(() => [
    { value: '0', label: 'Semua karyawan' },
    ...props.employees.map((employee) => ({ value: String(employee.id), label: employee.name })),
]);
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
                <SelectMenu
                    :model-value="status_filter"
                    @update:model-value="filterStatus"
                    :options="statusOptions"
                    variant="filter"
                />

                <SelectMenu
                    :model-value="kind_filter"
                    @update:model-value="filterKind"
                    :options="kindFilterOptions"
                    variant="filter"
                />

                <SelectMenu
                    v-if="can_manage"
                    :model-value="String(employee_id)"
                    @update:model-value="filterEmployee"
                    :options="employeeOptions"
                    variant="filter"
                />

                <button type="button" class="ui-btn ui-btn-primary" @click="openModal">Tambah Catatan</button>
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
                            <th class="px-4 py-3">Jenis</th>
                            <th class="px-4 py-3">Judul</th>
                            <th class="px-4 py-3">Detail</th>
                            <th v-if="can_manage" class="px-4 py-3">Karyawan</th>
                            <th class="px-4 py-3">Status</th>
                            <th class="whitespace-nowrap px-4 py-3">Aksi</th>
                        </tr>
                    </thead>
                    <tbody class="divide-y divide-zinc-100 dark:divide-zinc-800">
                        <tr v-for="note in notes" :key="note.id" class="hover:bg-zinc-50 dark:hover:bg-zinc-800/50">
                            <td class="whitespace-nowrap px-4 py-3 text-zinc-600 dark:text-zinc-400">
                                {{ formatDate(note.occurred_at) }}
                            </td>
                            <td class="px-4 py-3">
                                <span
                                    class="inline-flex items-center rounded-full px-1.5 py-0.5 text-[10px] font-medium bg-zinc-100 text-zinc-700 dark:bg-zinc-800 dark:text-zinc-300"
                                >
                                    {{ kindLabel(note.kind) }}
                                </span>
                            </td>
                            <td
                                class="px-4 py-3 font-medium text-zinc-900 dark:text-zinc-100 max-w-[12rem] truncate"
                                :title="note.title"
                            >
                                {{ note.title }}
                            </td>
                            <td
                                class="max-w-[20rem] px-4 py-3 text-zinc-700 dark:text-zinc-300 line-clamp-2"
                                :title="note.detail"
                            >
                                {{ note.detail }}
                            </td>
                            <td v-if="can_manage" class="whitespace-nowrap px-4 py-3 text-zinc-600 dark:text-zinc-400">
                                {{ note.employee_name }}
                            </td>
                            <td class="px-4 py-3">
                                <span :class="statusBadgeClass(note.status)">{{ statusLabel(note.status) }}</span>
                            </td>
                            <td class="whitespace-nowrap px-4 py-3 text-right">
                                <button
                                    type="button"
                                    class="ui-btn ui-btn-sm ui-btn-secondary"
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

        <!-- Modal Create -->
        <BaseDialog :open="showModal" title="Tambah Catatan" size="lg" @close="closeModal">
            <form class="space-y-4" @submit.prevent="submit">
                <p v-for="(messages, field) in errors" :key="field" class="text-sm text-red-600 dark:text-red-400">
                    {{ messages[0] }}
                </p>

                <FormField label="Jenis" required :error="errors.kind">
                    <SelectMenu v-model="form.kind" required :options="kindOptions" placeholder="Pilih jenis" />
                </FormField>

                <FormField label="Judul" required :error="errors.title">
                    <BaseInput
                        v-model="form.title"
                        type="text"
                        required
                        maxlength="200"
                        placeholder="Judul singkat catatan"
                    />
                </FormField>

                <FormField label="Detail" required :error="errors.detail">
                    <BaseTextarea
                        v-model="form.detail"
                        rows="4"
                        required
                        minlength="3"
                        maxlength="5000"
                        placeholder="Deskripsi lengkap kegiatan..."
                    />
                </FormField>

                <FormField label="Tanggal" required :error="errors.occurred_at">
                    <DateInput v-model="form.occurred_at" required />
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
