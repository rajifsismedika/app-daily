<script setup lang="ts">
import { Link, router } from '@inertiajs/vue3';
import { computed, onBeforeUnmount, onMounted, ref } from 'vue';

import BackButton from '@/components/leave/BackButton.vue';
import ConfirmDialog from '@/components/leave/ConfirmDialog.vue';
import { type LeaveDetail, STATUS_LABELS, formatDate, formatRange, statusBadgeClass } from '@/components/leave/leave';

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
    can_delete: boolean;
    document_version: string;
}>();

const ROLE_LABELS: Record<string, string> = { pemohon: 'Pemohon', pengganti: 'Pengganti', atasan: 'Atasan' };

const documentUrl = computed(() => `/leave/${props.leave.id}/document?v=${encodeURIComponent(props.document_version)}`);

const steps = computed<Signer[]>(() =>
    props.signers.length
        ? props.signers
        : [
              { role: 'pemohon', name: props.leave.employee_name },
              { role: 'pengganti', name: props.leave.replacement_name },
              { role: 'atasan', name: props.leave.supervisor_name },
          ].map((s, i) => ({
              ...s,
              email: '',
              status: 'pending',
              signing_order: i + 1,
              signed_at: null,
              signing_url: null,
          })),
);
/** Signers go in order; the first one still pending is on turn. */
const turn = computed(() =>
    props.leave.status === 'pending_signature' ? props.signers.find((s) => s.status === 'pending')?.role : undefined,
);
const myLink = computed(() => props.signers.find((s) => s.signing_url && s.status === 'pending')?.signing_url);

function signerState(s: Signer): string {
    if (s.status === 'signed') {
        const at = s.signed_at
            ? new Date(s.signed_at).toLocaleString('id-ID', { dateStyle: 'medium', timeStyle: 'short' })
            : '';
        return at ? `Sudah tanda tangan, ${at}` : 'Sudah tanda tangan';
    }
    if (s.status === 'declined') return 'Menolak';
    return turn.value === s.role ? 'Giliran tanda tangan' : 'Menunggu';
}

// ---- live signature updates ----
const live = computed(() => ['sending', 'pending_signature'].includes(props.leave.status));
const CHECK_EVERY = 5000;
let timer: number | undefined;
let checking = false;
let left = false;

function schedule() {
    window.clearTimeout(timer);
    if (live.value && !left) timer = window.setTimeout(check, CHECK_EVERY);
}

async function check() {
    window.clearTimeout(timer);
    if (checking || left || !live.value) return;
    if (document.hidden) return; // resumed by visibilitychange
    checking = true;
    try {
        if (props.leave.status === 'pending_signature') {
            const token = /XSRF-TOKEN=([^;]+)/.exec(document.cookie)?.[1] ?? '';
            await fetch(`/leave/${props.leave.id}/signatures`, {
                method: 'PUT',
                headers: { Accept: 'application/json', 'X-XSRF-TOKEN': decodeURIComponent(token) },
                credentials: 'same-origin',
            });
        }
    } catch {
        // Offline for a moment: the next round tries again.
    }
    if (left) return;
    router.reload({
        only: ['leave', 'signers', 'can_edit', 'can_send', 'can_delete', 'document_version'],
        showProgress: false,
        onFinish: () => {
            checking = false;
            schedule();
        },
    });
}

function onVisible() {
    if (!document.hidden) void check();
}

onMounted(() => {
    document.addEventListener('visibilitychange', onVisible);
    void check();
});
onBeforeUnmount(() => {
    left = true;
    window.clearTimeout(timer);
    document.removeEventListener('visibilitychange', onVisible);
});

// ---- actions ----
const asking = ref<'send' | 'delete' | null>(null);
const busy = ref(false);

function run() {
    if (busy.value || !asking.value) return;
    const options = {
        preserveScroll: true,
        onStart: () => (busy.value = true),
        onSuccess: () => schedule(),
        onFinish: () => {
            busy.value = false;
            asking.value = null;
        },
    };
    if (asking.value === 'delete') router.delete(`/leave/${props.leave.id}`, options);
    else router.post(`/leave/${props.leave.id}/send`, {}, { ...options, preserveState: true });
}

const surface = 'rounded-3xl bg-white p-5 shadow-sm dark:bg-zinc-900';
const heading = 'text-sm font-semibold text-zinc-900 dark:text-zinc-100';
const dt = 'text-xs text-zinc-500';
const dd = 'mt-0.5 text-sm text-zinc-900 dark:text-zinc-100 break-words whitespace-pre-line';
const quiet =
    'inline-flex h-11 items-center rounded-full px-4 text-sm font-medium transition-colors focus-visible:ring-2 focus-visible:outline-none';
</script>

<template>
    <div class="flex flex-col gap-6">
        <div class="flex flex-col gap-4 md:flex-row md:items-end md:justify-between">
            <div>
                <BackButton href="/leave" />
                <div class="mt-4 flex flex-wrap items-center gap-3">
                    <h1 class="text-2xl font-semibold text-zinc-900 dark:text-zinc-100">
                        Cuti {{ leave.employee_name }}
                    </h1>
                    <span :class="statusBadgeClass(leave.status)" aria-live="polite">
                        {{ STATUS_LABELS[leave.status] ?? leave.status }}
                    </span>
                </div>
                <p class="mt-1 text-sm text-zinc-600 dark:text-zinc-400">
                    {{ formatRange(leave.start_date, leave.end_date) }} · {{ leave.total_days }} hari kerja
                </p>
            </div>
            <div class="flex flex-wrap items-center gap-1">
                <button
                    v-if="can_delete"
                    type="button"
                    :class="[
                        quiet,
                        'text-red-700 hover:bg-red-50 focus-visible:ring-red-600 dark:text-red-400 dark:hover:bg-red-950',
                    ]"
                    @click="asking = 'delete'"
                >
                    Hapus
                </button>
                <Link
                    v-if="can_edit"
                    :href="`/leave/${leave.id}/edit`"
                    :class="[
                        quiet,
                        'text-zinc-700 hover:bg-zinc-200/70 focus-visible:ring-indigo-600 dark:text-zinc-300 dark:hover:bg-zinc-800',
                    ]"
                >
                    Ubah
                </Link>
                <button
                    v-if="can_send"
                    type="button"
                    class="ml-1 inline-flex h-11 items-center rounded-full bg-indigo-600 px-5 text-sm font-semibold text-white shadow-sm transition-colors hover:bg-indigo-700 focus-visible:ring-2 focus-visible:ring-indigo-600 focus-visible:ring-offset-2 focus-visible:outline-none"
                    @click="asking = 'send'"
                >
                    {{ leave.status === 'failed' ? 'Coba Kirim Lagi' : 'Simpan & Kirim' }}
                </button>
                <a
                    v-if="myLink"
                    :href="myLink"
                    target="_blank"
                    rel="noopener"
                    class="ml-1 inline-flex h-11 items-center rounded-full bg-indigo-600 px-5 text-sm font-semibold text-white shadow-sm transition-colors hover:bg-indigo-700 focus-visible:ring-2 focus-visible:ring-indigo-600 focus-visible:ring-offset-2 focus-visible:outline-none"
                >
                    Tanda Tangan Sekarang
                </a>
            </div>
        </div>

        <p
            v-if="leave.last_error && (leave.status === 'failed' || leave.status === 'sending')"
            role="alert"
            class="rounded-2xl bg-red-50 p-4 text-sm text-red-800 dark:bg-red-950/60 dark:text-red-200"
        >
            {{ leave.status === 'sending' ? 'Documenso belum terjangkau, dicoba ulang otomatis: ' : 'Gagal dikirim: '
            }}{{ leave.last_error }}
        </p>

        <div class="grid items-start gap-6 lg:grid-cols-[minmax(0,1fr)_20rem]">
            <section :class="[surface, 'order-2 lg:order-1']" aria-labelledby="document-title">
                <div class="mb-3 flex items-center justify-between gap-2">
                    <h2 id="document-title" :class="heading">Dokumen</h2>
                    <a
                        :href="documentUrl"
                        target="_blank"
                        rel="noopener"
                        class="rounded-full px-3 py-1.5 text-sm font-medium text-indigo-700 hover:bg-indigo-50 focus-visible:ring-2 focus-visible:ring-indigo-600 focus-visible:outline-none dark:text-indigo-300 dark:hover:bg-indigo-950"
                    >
                        Buka PDF
                    </a>
                </div>
                <iframe
                    :key="document_version"
                    :src="`${documentUrl}#toolbar=0&view=FitH`"
                    title="Form Cuti dan Form PTK"
                    class="h-[75vh] min-h-96 w-full rounded-2xl bg-zinc-100 dark:bg-zinc-800"
                />
            </section>

            <div class="order-1 flex flex-col gap-6 lg:order-2">
                <section :class="surface" aria-labelledby="signers-title">
                    <h2 id="signers-title" :class="heading">Tanda tangan</h2>
                    <ol class="mt-4 flex flex-col gap-5" aria-live="polite">
                        <li v-for="(s, i) in steps" :key="s.role" class="relative flex gap-3">
                            <span
                                v-if="i < steps.length - 1"
                                class="absolute top-8 -bottom-5 left-4 w-px -translate-x-1/2 bg-zinc-200 dark:bg-zinc-700"
                                aria-hidden="true"
                            />
                            <span
                                class="relative flex h-8 w-8 shrink-0 items-center justify-center rounded-full text-sm font-semibold"
                                :class="
                                    s.status === 'signed'
                                        ? 'bg-emerald-600 text-white'
                                        : s.status === 'declined'
                                          ? 'bg-red-600 text-white'
                                          : turn === s.role
                                            ? 'bg-indigo-600 text-white'
                                            : 'bg-zinc-200 text-zinc-700 dark:bg-zinc-700 dark:text-zinc-200'
                                "
                                aria-hidden="true"
                            >
                                <svg
                                    v-if="s.status === 'signed'"
                                    viewBox="0 0 20 20"
                                    class="h-4 w-4"
                                    fill="none"
                                    stroke="currentColor"
                                    stroke-width="3"
                                >
                                    <path d="M4 10.5l4 4 8-9" stroke-linecap="round" stroke-linejoin="round" />
                                </svg>
                                <template v-else>{{ s.signing_order }}</template>
                            </span>
                            <div class="min-w-0 text-sm">
                                <p class="font-medium break-words text-zinc-900 dark:text-zinc-100">{{ s.name }}</p>
                                <p class="text-xs text-zinc-500">
                                    {{ ROLE_LABELS[s.role] ?? s.role
                                    }}<template v-if="signers.length"> · {{ signerState(s) }}</template>
                                </p>
                            </div>
                        </li>
                    </ol>
                    <p v-if="live" class="mt-5 flex items-center gap-2 text-xs text-zinc-600 dark:text-zinc-400">
                        <span
                            class="h-2 w-2 rounded-full bg-emerald-500 motion-safe:animate-pulse"
                            aria-hidden="true"
                        />
                        Diperbarui otomatis
                    </p>
                </section>

                <section :class="surface" aria-labelledby="summary-title">
                    <h2 id="summary-title" :class="heading">Ringkasan</h2>
                    <dl class="mt-4 flex flex-col gap-4">
                        <div>
                            <dt :class="dt">Keperluan cuti</dt>
                            <dd :class="dd">
                                {{ leave.leave_type_other || leave.leave_type_label }}
                            </dd>
                        </div>
                        <div>
                            <dt :class="dt">Masuk kembali</dt>
                            <dd :class="dd">{{ formatDate(leave.return_date) }}</dd>
                        </div>
                        <div>
                            <dt :class="dt">Keterangan</dt>
                            <dd :class="dd">{{ leave.notes }}</dd>
                        </div>
                        <div>
                            <dt :class="dt">Alamat yang dituju</dt>
                            <dd :class="dd">{{ leave.destination }}</dd>
                        </div>
                        <div>
                            <dt :class="dt">Tugas yang didelegasikan</dt>
                            <dd class="mt-1">
                                <ul class="flex flex-col gap-2">
                                    <li
                                        v-for="(task, i) in leave.handover_tasks"
                                        :key="task.id ?? i"
                                        class="text-sm text-zinc-900 dark:text-zinc-100"
                                    >
                                        <span class="break-words whitespace-pre-line">{{ task.description }}</span>
                                        <span class="block text-xs text-zinc-500">
                                            Jatuh tempo {{ formatDate(task.due_date) }}
                                        </span>
                                    </li>
                                </ul>
                            </dd>
                        </div>
                    </dl>
                </section>
            </div>
        </div>

        <ConfirmDialog
            :open="asking === 'send'"
            title="Kirim untuk tanda tangan?"
            confirm-label="Simpan & Kirim"
            busy-label="Mengirim…"
            :busy="busy"
            @confirm="run"
            @close="asking = null"
        >
            Data dikunci, PDF dibuat, lalu email tanda tangan dikirim berurutan ke pemohon, pengganti, dan atasan.
        </ConfirmDialog>
        <ConfirmDialog
            :open="asking === 'delete'"
            title="Hapus pengajuan cuti?"
            confirm-label="Hapus"
            busy-label="Menghapus…"
            :busy="busy"
            danger
            @confirm="run"
            @close="asking = null"
        >
            Dihapus permanen.
            <template v-if="signers.length">
                Dokumennya di Documenso ikut dihapus dan tidak bisa ditandatangani lagi.
            </template>
        </ConfirmDialog>
    </div>
</template>
