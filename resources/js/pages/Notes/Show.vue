<script setup lang="ts">
import { reactive, ref } from 'vue';
import { Link, router } from '@inertiajs/vue3';

interface EvidenceRow {
    id: number;
    note_id: number;
    kind: string;
    path_or_url: string;
    label: string | null;
    uploaded_by_employee_id: number;
    uploaded_by_name: string;
    created_at: string;
}

interface AuditEventRow {
    id: number;
    actor_employee_id: number;
    actor_name: string;
    action: string;
    target_type: string;
    target_id: number;
    before: Record<string, unknown> | null;
    after: Record<string, unknown> | null;
    created_at: string;
}

interface NoteDetail {
    id: number;
    employee_id: number;
    employee_name: string;
    kind: string;
    title: string;
    detail: string;
    occurred_at: string;
    status: string;
    reviewed_by_employee_id: number | null;
    reviewed_by_name: string | null;
    reviewed_at: string | null;
    reject_reason: string | null;
    backfilled_at: string | null;
    backfilled_by_name: string | null;
    created_at: string;
    updated_at: string;
}

const props = withDefaults(
    defineProps<{
        note: NoteDetail;
        evidences?: EvidenceRow[];
        audit_events?: AuditEventRow[];
        can_submit?: boolean;
        can_verify?: boolean;
        can_edit_evidence?: boolean;
    }>(),
    {
        evidences: () => [],
        audit_events: () => [],
        can_submit: false,
        can_verify: false,
        can_edit_evidence: false,
    },
);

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

function formatDate(dateStr: string | null | undefined): string {
    return dateStr ?? '—';
}

function isFileKind(kind: string): boolean {
    return kind === 'file';
}

function isLinkKind(kind: string): boolean {
    return kind === 'link';
}

function actionLabel(action: string): string {
    const labels: Record<string, string> = {
        create: 'Dibuat',
        submit: 'Disubmit',
        verify: 'Diverifikasi',
        reject: 'Ditolak',
        backfill: 'Backfill',
        update: 'Diupdate',
        delete: 'Dihapus',
    };
    return labels[action] ?? action;
}

function submitNote() {
    router.post(`/notes/${props.note.id}/submit`, { note_id: props.note.id }, { preserveScroll: true });
}

function verifyNote() {
    router.post(`/notes/${props.note.id}/verify`, { note_id: props.note.id }, { preserveScroll: true });
}

function showRejectModal() {
    // This will be handled by a modal component
    // For now, use browser prompt
    const reason = prompt('Alasan penolakan:');
    if (reason && reason.trim()) {
        router.post(
            `/notes/${props.note.id}/reject`,
            { note_id: props.note.id, reject_reason: reason.trim() },
            { preserveScroll: true },
        );
    }
}

const showEvidenceModal = ref(false);
const processing = ref(false);
const evidenceErrors = reactive<Record<string, string[]>>({});
const evidenceForm = reactive({ kind: 'link', label: '', path_or_url: '' });

function clearEvidenceErrors() {
    for (const key of Object.keys(evidenceErrors)) delete evidenceErrors[key];
}

function openEvidenceModal() {
    clearEvidenceErrors();
    evidenceForm.kind = 'link';
    evidenceForm.label = '';
    evidenceForm.path_or_url = '';
    showEvidenceModal.value = true;
}

function closeEvidenceModal() {
    showEvidenceModal.value = false;
}

function submitEvidence() {
    if (processing.value) return;

    router.post(
        `/notes/${props.note.id}/evidences`,
        {
            note_id: props.note.id,
            kind: evidenceForm.kind,
            label: evidenceForm.label.trim() || null,
            path_or_url: evidenceForm.path_or_url,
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
                clearEvidenceErrors();
                closeEvidenceModal();
            },
            onError: (bag) => {
                clearEvidenceErrors();
                Object.assign(evidenceErrors, bag);
            },
        },
    );
}

function deleteEvidence(evidenceId: number) {
    if (confirm('Hapus bukti ini?')) {
        router.delete(`/notes/${props.note.id}/evidences/${evidenceId}`, { preserveScroll: true });
    }
}
</script>

<template>
    <div class="flex flex-col gap-4">
        <div class="flex flex-col gap-2 sm:flex-row sm:items-center sm:justify-between">
            <div>
                <h1 class="text-2xl font-semibold text-zinc-900 dark:text-zinc-100">
                    {{ note.title }}
                </h1>
                <p class="text-sm text-zinc-500 dark:text-zinc-400">
                    {{ kindLabel(note.kind) }} · {{ formatDate(note.occurred_at) }} · Dicatat pada
                    {{ formatDate(note.created_at) }}
                </p>
            </div>

            <div class="flex flex-wrap items-center gap-2">
                <Link
                    href="/notes"
                    class="rounded-md border border-zinc-300 bg-white px-3 py-1.5 text-sm font-medium text-zinc-700 hover:bg-zinc-50 dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-300 dark:hover:bg-zinc-800"
                >
                    Kembali ke daftar
                </Link>
            </div>
        </div>

        <!-- Note Info -->
        <div
            class="overflow-hidden rounded-lg border border-zinc-200 bg-white shadow-sm dark:border-zinc-800 dark:bg-zinc-900"
        >
            <div class="border-b border-zinc-200 bg-zinc-50 px-4 py-3 dark:border-zinc-800 dark:bg-zinc-800">
                <h2 class="text-sm font-medium uppercase tracking-wide text-zinc-500 dark:text-zinc-400">
                    Informasi Catatan
                </h2>
            </div>
            <div class="p-4 space-y-3">
                <dl class="grid grid-cols-1 sm:grid-cols-2 gap-x-4 gap-y-3 text-sm">
                    <div>
                        <dt class="text-zinc-500 dark:text-zinc-400">Status</dt>
                        <dd class="mt-0.5">
                            <span :class="statusBadgeClass(note.status)">{{ statusLabel(note.status) }}</span>
                        </dd>
                    </div>
                    <div>
                        <dt class="text-zinc-500 dark:text-zinc-400">Jenis</dt>
                        <dd class="mt-0.5">
                            <span
                                class="inline-flex items-center rounded-full px-1.5 py-0.5 text-[10px] font-medium bg-zinc-100 text-zinc-700 dark:bg-zinc-800 dark:text-zinc-300"
                            >
                                {{ kindLabel(note.kind) }}
                            </span>
                        </dd>
                    </div>
                    <div>
                        <dt class="text-zinc-500 dark:text-zinc-400">Tanggal kegiatan</dt>
                        <dd class="mt-0.5">{{ formatDate(note.occurred_at) }}</dd>
                    </div>
                    <div>
                        <dt class="text-zinc-500 dark:text-zinc-400">Karyawan</dt>
                        <dd class="mt-0.5">{{ note.employee_name }}</dd>
                    </div>
                    <div v-if="note.reviewed_by_name" class="sm:col-span-2">
                        <dt class="text-zinc-500 dark:text-zinc-400">Diverifikasi oleh</dt>
                        <dd class="mt-0.5">{{ note.reviewed_by_name }}</dd>
                    </div>
                    <div v-if="note.reviewed_at" class="sm:col-span-2">
                        <dt class="text-zinc-500 dark:text-zinc-400">Tanggal verifikasi</dt>
                        <dd class="mt-0.5">{{ formatDate(note.reviewed_at) }}</dd>
                    </div>
                    <div v-if="note.reject_reason" class="sm:col-span-2">
                        <dt class="text-zinc-500 dark:text-zinc-400">Alasan penolakan</dt>
                        <dd class="mt-0.5 text-red-600 dark:text-red-400">{{ note.reject_reason }}</dd>
                    </div>
                    <div v-if="note.backfilled_at" class="sm:col-span-2">
                        <dt class="text-zinc-500 dark:text-zinc-400">Backfill oleh</dt>
                        <dd class="mt-0.5">{{ note.backfilled_by_name }} pada {{ formatDate(note.backfilled_at) }}</dd>
                    </div>
                    <div class="sm:col-span-2">
                        <dt class="text-zinc-500 dark:text-zinc-400">Judul</dt>
                        <dd class="mt-0.5 font-medium">{{ note.title }}</dd>
                    </div>
                    <div class="sm:col-span-2">
                        <dt class="text-zinc-500 dark:text-zinc-400">Detail</dt>
                        <dd class="mt-0.5 whitespace-pre-wrap">{{ note.detail }}</dd>
                    </div>
                </dl>
            </div>
        </div>

        <!-- Actions for draft/submitted notes -->
        <div v-if="can_submit || can_verify" class="flex flex-wrap gap-2">
            <button
                v-if="can_submit"
                type="button"
                class="rounded-md bg-indigo-600 px-3 py-1.5 text-sm font-semibold text-white shadow-sm hover:bg-indigo-500"
                @click="submitNote"
            >
                Submit untuk Verifikasi
            </button>
            <button
                v-if="can_verify && note.status === 'submitted'"
                type="button"
                class="rounded-md bg-emerald-600 px-3 py-1.5 text-sm font-semibold text-white shadow-sm hover:bg-emerald-500"
                @click="verifyNote"
            >
                Verifikasi
            </button>
            <button
                v-if="can_verify && note.status === 'submitted'"
                type="button"
                class="rounded-md bg-red-600 px-3 py-1.5 text-sm font-semibold text-white shadow-sm hover:bg-red-500"
                @click="showRejectModal"
            >
                Tolak
            </button>
        </div>

        <!-- Evidences -->
        <div
            class="overflow-hidden rounded-lg border border-zinc-200 bg-white shadow-sm dark:border-zinc-800 dark:bg-zinc-900"
        >
            <div
                class="border-b border-zinc-200 bg-zinc-50 px-4 py-3 dark:border-zinc-800 dark:bg-zinc-800 flex items-center justify-between"
            >
                <h2 class="text-sm font-medium uppercase tracking-wide text-zinc-500 dark:text-zinc-400">
                    Bukti ({{ evidences.length }})
                </h2>
                <button
                    v-if="can_edit_evidence"
                    type="button"
                    class="rounded border border-zinc-300 bg-white px-2 py-1 text-xs font-medium text-zinc-700 hover:bg-zinc-50 dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-300 dark:hover:bg-zinc-800"
                    @click="openEvidenceModal"
                >
                    Tambah Bukti
                </button>
            </div>
            <div class="p-4">
                <div v-if="evidences.length === 0" class="text-center py-8 text-sm text-zinc-500 dark:text-zinc-400">
                    Belum ada bukti.
                </div>
                <div v-else class="space-y-3">
                    <div
                        v-for="evidence in evidences"
                        :key="evidence.id"
                        class="flex flex-col sm:flex-row sm:items-center gap-3 rounded border border-zinc-200 p-3 dark:border-zinc-800"
                    >
                        <div class="flex items-center gap-3 flex-1 min-w-0">
                            <span
                                v-if="isFileKind(evidence.kind)"
                                class="inline-flex items-center rounded-full px-1.5 py-0.5 text-[10px] font-medium bg-blue-100 text-blue-800 dark:bg-blue-900/40 dark:text-blue-300"
                            >
                                File
                            </span>
                            <span
                                v-else
                                class="inline-flex items-center rounded-full px-1.5 py-0.5 text-[10px] font-medium bg-purple-100 text-purple-800 dark:bg-purple-900/40 dark:text-purple-300"
                            >
                                Link
                            </span>
                            <div class="min-w-0">
                                <p
                                    class="font-mono text-sm text-zinc-700 dark:text-zinc-300 truncate"
                                    :title="evidence.path_or_url"
                                >
                                    {{ evidence.path_or_url }}
                                </p>
                                <p
                                    v-if="evidence.label"
                                    class="text-[11px] text-zinc-500 dark:text-zinc-400 truncate"
                                    :title="evidence.label"
                                >
                                    {{ evidence.label }}
                                </p>
                            </div>
                        </div>
                        <div class="flex items-center gap-2 text-xs text-zinc-500 dark:text-zinc-400">
                            <span>{{ evidence.uploaded_by_name }}</span>
                            <span>{{ formatDate(evidence.created_at) }}</span>
                            <button
                                v-if="can_edit_evidence"
                                type="button"
                                class="text-red-600 hover:text-red-900 dark:text-red-400 dark:hover:text-red-300"
                                @click="deleteEvidence(evidence.id)"
                            >
                                Hapus
                            </button>
                        </div>
                    </div>
                </div>
            </div>
        </div>

        <!-- Audit Events -->
        <div
            class="overflow-hidden rounded-lg border border-zinc-200 bg-white shadow-sm dark:border-zinc-800 dark:bg-zinc-900"
        >
            <div class="border-b border-zinc-200 bg-zinc-50 px-4 py-3 dark:border-zinc-800 dark:bg-zinc-800">
                <h2 class="text-sm font-medium uppercase tracking-wide text-zinc-500 dark:text-zinc-400">
                    Riwayat Audit ({{ audit_events.length }})
                </h2>
            </div>
            <div class="overflow-x-auto">
                <table class="w-full text-xs">
                    <thead
                        class="bg-zinc-50 text-left font-medium uppercase tracking-wide text-zinc-500 dark:bg-zinc-800"
                    >
                        <tr>
                            <th class="px-2 py-1.5">Waktu</th>
                            <th class="px-2 py-1.5">Aktor</th>
                            <th class="px-2 py-1.5">Aksi</th>
                            <th class="px-2 py-1.5">Target</th>
                            <th class="px-2 py-1.5">Sebelum</th>
                            <th class="px-2 py-1.5">Sesudah</th>
                        </tr>
                    </thead>
                    <tbody class="divide-y divide-zinc-200 dark:divide-zinc-800">
                        <tr
                            v-for="event in audit_events"
                            :key="event.id"
                            class="hover:bg-zinc-50 dark:hover:bg-zinc-800/50"
                        >
                            <td class="whitespace-nowrap px-2 py-1.5 text-zinc-600 dark:text-zinc-400">
                                {{ formatDate(event.created_at) }}
                            </td>
                            <td class="px-2 py-1.5">{{ event.actor_name }}</td>
                            <td class="px-2 py-1.5">
                                <span
                                    class="inline-flex items-center rounded-full px-1.5 py-0.5 text-[10px] font-medium bg-zinc-100 text-zinc-700 dark:bg-zinc-800 dark:text-zinc-300"
                                >
                                    {{ actionLabel(event.action) }}
                                </span>
                            </td>
                            <td class="px-2 py-1.5 font-mono">{{ event.target_type }} #{{ event.target_id }}</td>
                            <td class="max-w-[16rem] px-2 py-1.5">
                                <pre
                                    v-if="event.before"
                                    class="text-[10px] text-zinc-600 dark:text-zinc-400 overflow-auto max-h-16"
                                    >{{ JSON.stringify(event.before, null, 2) }}</pre>
                                <span v-else class="text-zinc-400">—</span>
                            </td>
                            <td class="max-w-[16rem] px-2 py-1.5">
                                <pre
                                    v-if="event.after"
                                    class="text-[10px] text-zinc-600 dark:text-zinc-400 overflow-auto max-h-16"
                                    >{{ JSON.stringify(event.after, null, 2) }}</pre>
                                <span v-else class="text-zinc-400">—</span>
                            </td>
                        </tr>
                        <tr v-if="audit_events.length === 0">
                            <td colspan="6" class="px-2 py-8 text-center text-sm text-zinc-500">
                                Belum ada riwayat audit.
                            </td>
                        </tr>
                    </tbody>
                </table>
            </div>
        </div>

        <!-- Modal Tambah Bukti -->
        <Teleport to="body">
            <div v-if="showEvidenceModal" class="fixed inset-0 z-50 overflow-y-auto">
                <div class="flex min-h-full items-center justify-center p-4">
                    <div class="fixed inset-0 bg-black/50" @click="closeEvidenceModal" />
                    <div class="relative w-full max-w-md rounded-lg bg-white shadow-xl dark:bg-zinc-900">
                        <div
                            class="flex items-center justify-between border-b border-zinc-200 px-4 py-3 dark:border-zinc-800"
                        >
                            <h2 class="text-lg font-semibold text-zinc-900 dark:text-zinc-100">Tambah Bukti</h2>
                            <button
                                type="button"
                                class="text-zinc-500 hover:text-zinc-900 dark:text-zinc-400 dark:hover:text-zinc-100"
                                @click="closeEvidenceModal"
                            >
                                ✕
                            </button>
                        </div>
                        <form class="space-y-4 p-4" @submit.prevent="submitEvidence">
                            <label class="flex flex-col gap-1 text-xs text-zinc-500 dark:text-zinc-400">
                                Jenis <span class="text-red-500">*</span>
                                <select
                                    v-model="evidenceForm.kind"
                                    class="rounded border border-zinc-300 bg-white px-2 py-1.5 text-sm dark:border-zinc-700 dark:bg-zinc-800 dark:text-zinc-100"
                                >
                                    <option value="link">Link</option>
                                    <option value="file">File</option>
                                </select>
                                <span v-if="evidenceErrors.kind" class="text-red-600 dark:text-red-400">{{
                                    evidenceErrors.kind[0]
                                }}</span>
                            </label>
                            <label class="flex flex-col gap-1 text-xs text-zinc-500 dark:text-zinc-400">
                                {{ evidenceForm.kind === 'link' ? 'URL' : 'Lokasi/URL berkas' }}
                                <span class="text-red-500">*</span>
                                <input
                                    v-model="evidenceForm.path_or_url"
                                    :type="evidenceForm.kind === 'link' ? 'url' : 'text'"
                                    required
                                    class="rounded border border-zinc-300 bg-white px-2 py-1.5 text-sm dark:border-zinc-700 dark:bg-zinc-800 dark:text-zinc-100"
                                    :placeholder="evidenceForm.kind === 'link' ? 'https://…' : 'Lokasi atau URL berkas'"
                                />
                                <span v-if="evidenceErrors.path_or_url" class="text-red-600 dark:text-red-400">{{
                                    evidenceErrors.path_or_url[0]
                                }}</span>
                            </label>
                            <label class="flex flex-col gap-1 text-xs text-zinc-500 dark:text-zinc-400">
                                Label (opsional)
                                <input
                                    v-model="evidenceForm.label"
                                    type="text"
                                    maxlength="200"
                                    class="rounded border border-zinc-300 bg-white px-2 py-1.5 text-sm dark:border-zinc-700 dark:bg-zinc-800 dark:text-zinc-100"
                                />
                                <span v-if="evidenceErrors.label" class="text-red-600 dark:text-red-400">{{
                                    evidenceErrors.label[0]
                                }}</span>
                            </label>
                            <p
                                v-for="(messages, field) in evidenceErrors"
                                v-show="!['kind', 'path_or_url', 'label'].includes(String(field))"
                                :key="field"
                                class="text-sm text-red-600 dark:text-red-400"
                            >
                                {{ messages[0] }}
                            </p>
                            <div class="flex justify-end gap-2 border-t border-zinc-200 pt-2 dark:border-zinc-800">
                                <button
                                    type="button"
                                    class="rounded-md border border-zinc-300 bg-white px-3 py-1.5 text-sm font-medium text-zinc-700 hover:bg-zinc-50 dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-300 dark:hover:bg-zinc-800"
                                    @click="closeEvidenceModal"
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
