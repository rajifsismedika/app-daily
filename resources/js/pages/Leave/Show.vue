<script setup lang="ts">
import { Link, router } from '@inertiajs/vue3';
import { ref } from 'vue';

import { type LeaveDetail, STATUS_LABELS, formatDate, statusBadgeClass } from '@/components/leave/leave';

interface Signer {
    role: string;
    name: string;
    email: string;
    status: string;
    signing_order: number;
    signed_at: string | null;
    signing_url: string | null;
}

const props = defineProps<{
    leave: LeaveDetail;
    signers: Signer[];
    can_edit: boolean;
    can_send: boolean;
}>();

const ROLE_LABELS: Record<string, string> = { pemohon: 'Pemohon', pengganti: 'Pengganti', atasan: 'Atasan' };
const SIGNER_STATUS: Record<string, string> = { pending: 'Belum', signed: 'Sudah tanda tangan', declined: 'Menolak' };

const sending = ref(false);

function sendForSignature() {
    if (sending.value) return;
    if (!window.confirm('Kirim ke Documenso? Pemohon, pengganti, dan atasan menerima email tanda tangan berurutan.')) return;
    router.post(`/leave/${props.leave.id}/send`, {}, {
        onStart: () => (sending.value = true),
        onFinish: () => (sending.value = false),
    });
}

const confirming = ref(false);

function confirmLeave() {
    if (confirming.value) return;
    if (!window.confirm('Konfirmasi pengajuan? Data dikunci dan PDF dibuat.')) return;
    router.post(`/leave/${props.leave.id}/confirm`, {}, {
        onStart: () => (confirming.value = true),
        onFinish: () => (confirming.value = false),
    });
}

const card = 'rounded-lg border border-zinc-200 bg-white p-4 shadow-sm dark:border-zinc-800 dark:bg-zinc-900';
const dt = 'text-xs font-medium uppercase tracking-wide text-zinc-500';
const dd = 'text-sm text-zinc-900 dark:text-zinc-100';
</script>

<template>
    <div class="flex flex-col gap-4">
        <div class="flex items-center justify-between gap-3">
            <div>
                <Link href="/leave" class="text-xs text-indigo-600 hover:underline dark:text-indigo-400">← Cuti</Link>
                <h1 class="text-2xl font-semibold text-zinc-900 dark:text-zinc-100">Cuti {{ leave.employee_name }}</h1>
            </div>
            <div class="flex items-center gap-2">
                <span :class="statusBadgeClass(leave.status)">{{ STATUS_LABELS[leave.status] ?? leave.status }}</span>
                <a
                    :href="`/leave/${leave.id}/document`"
                    target="_blank"
                    rel="noopener"
                    class="rounded-md border border-zinc-300 px-3 py-1.5 text-sm font-medium text-zinc-700 hover:bg-zinc-50 dark:border-zinc-700 dark:text-zinc-300 dark:hover:bg-zinc-800"
                >
                    {{ leave.status === 'draft' ? 'Pratinjau PDF' : leave.status === 'completed' ? 'Unduh PDF bertanda tangan' : 'Unduh PDF' }}
                </a>
                <Link
                    v-if="can_edit"
                    :href="`/leave/${leave.id}/edit`"
                    class="rounded-md border border-zinc-300 px-3 py-1.5 text-sm font-medium text-zinc-700 hover:bg-zinc-50 dark:border-zinc-700 dark:text-zinc-300 dark:hover:bg-zinc-800"
                >
                    Ubah
                </Link>
                <button
                    v-if="can_send"
                    type="button"
                    :disabled="sending"
                    class="rounded-md bg-emerald-600 px-3 py-1.5 text-sm font-semibold text-white shadow-sm hover:bg-emerald-500 disabled:opacity-50"
                    @click="sendForSignature"
                >
                    {{ leave.status === 'failed' ? 'Coba Kirim Lagi' : 'Kirim untuk Tanda Tangan' }}
                </button>
                <button
                    v-if="can_edit"
                    type="button"
                    :disabled="confirming"
                    class="rounded-md bg-indigo-600 px-3 py-1.5 text-sm font-semibold text-white shadow-sm hover:bg-indigo-500 disabled:opacity-50"
                    @click="confirmLeave"
                >
                    {{ confirming ? 'Membuat PDF…' : 'Konfirmasi & Buat PDF' }}
                </button>
            </div>
        </div>

        <p
            v-if="leave.last_error && (leave.status === 'failed' || leave.status === 'sending')"
            class="rounded-md border border-red-200 bg-red-50 p-3 text-sm text-red-800 dark:border-red-900 dark:bg-red-950/40 dark:text-red-300"
        >
            {{ leave.status === 'sending' ? 'Documenso belum terjangkau, dicoba ulang otomatis: ' : 'Gagal dikirim: ' }}{{ leave.last_error }}
        </p>

        <section v-if="signers.length" :class="card">
            <h2 class="mb-3 text-sm font-semibold text-zinc-900 dark:text-zinc-100">Tanda tangan</h2>
            <ol class="flex flex-col gap-2 text-sm">
                <li v-for="s in signers" :key="s.role" class="flex flex-wrap items-center justify-between gap-2">
                    <span class="text-zinc-800 dark:text-zinc-200">
                        {{ s.signing_order }}. {{ ROLE_LABELS[s.role] ?? s.role }} — {{ s.name }}
                        <span class="text-zinc-500">({{ s.email }})</span>
                    </span>
                    <span class="flex items-center gap-2">
                        <span class="text-xs text-zinc-500">{{ SIGNER_STATUS[s.status] ?? s.status }}</span>
                        <a
                            v-if="s.signing_url && s.status === 'pending'"
                            :href="s.signing_url"
                            target="_blank"
                            rel="noopener"
                            class="rounded border border-zinc-300 px-2 py-0.5 text-[11px] hover:bg-zinc-50 dark:border-zinc-700 dark:hover:bg-zinc-800"
                        >
                            Tanda tangan sekarang
                        </a>
                    </span>
                </li>
            </ol>
        </section>

        <section :class="card">
            <dl class="grid gap-4 sm:grid-cols-2 lg:grid-cols-3">
                <div>
                    <dt :class="dt">Keperluan cuti</dt>
                    <dd :class="dd">
                        {{ leave.leave_type_label }}<span v-if="leave.leave_type_other"> — {{ leave.leave_type_other }}</span>
                    </dd>
                </div>
                <div>
                    <dt :class="dt">Tanggal</dt>
                    <dd :class="dd">{{ formatDate(leave.start_date) }} – {{ formatDate(leave.end_date) }} ({{ leave.total_days }} hari kerja)</dd>
                </div>
                <div>
                    <dt :class="dt">Masuk kembali</dt>
                    <dd :class="dd">{{ formatDate(leave.return_date) }}</dd>
                </div>
                <div>
                    <dt :class="dt">Atasan</dt>
                    <dd :class="dd">
                        {{ leave.supervisor_name || '—' }}
                        <span v-if="leave.supervisor_email" class="text-zinc-500">({{ leave.supervisor_email }})</span>
                    </dd>
                </div>
                <div>
                    <dt :class="dt">Nama Karyawan Pengganti</dt>
                    <dd :class="dd">
                        {{ leave.replacement_name }}
                        <span class="text-zinc-500">({{ leave.replacement_email }})</span>
                    </dd>
                </div>
                <div class="sm:col-span-2 lg:col-span-3">
                    <dt :class="dt">Keterangan cuti</dt>
                    <dd :class="[dd, 'whitespace-pre-line']">{{ leave.notes }}</dd>
                </div>
                <div class="sm:col-span-2 lg:col-span-3">
                    <dt :class="dt">Alamat yang dituju (cuti)</dt>
                    <dd :class="[dd, 'whitespace-pre-line']">{{ leave.destination }}</dd>
                </div>
            </dl>
        </section>

        <section :class="card">
            <h2 class="mb-3 text-sm font-semibold text-zinc-900 dark:text-zinc-100">Form PTK — Pendelegasian Tugas</h2>
            <table class="w-full text-xs">
                <thead class="bg-zinc-50 text-left font-medium uppercase tracking-wide text-zinc-500 dark:bg-zinc-800">
                    <tr>
                        <th class="w-10 px-2 py-1.5">No</th>
                        <th class="px-2 py-1.5">Uraian tugas</th>
                        <th class="px-2 py-1.5">Tenggat</th>
                    </tr>
                </thead>
                <tbody class="divide-y divide-zinc-200 dark:divide-zinc-800">
                    <tr v-for="(task, i) in leave.handover_tasks" :key="task.id ?? i">
                        <td class="px-2 py-1.5 text-zinc-500">{{ i + 1 }}</td>
                        <td class="whitespace-pre-line px-2 py-1.5 text-zinc-800 dark:text-zinc-200">{{ task.description }}</td>
                        <td class="whitespace-nowrap px-2 py-1.5 text-zinc-600 dark:text-zinc-400">{{ formatDate(task.due_date) }}</td>
                    </tr>
                </tbody>
            </table>
        </section>
    </div>
</template>
