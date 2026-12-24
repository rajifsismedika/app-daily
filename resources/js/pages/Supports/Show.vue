<script setup lang="ts">
import { computed } from 'vue';
import { Link, router } from '@inertiajs/vue3';

import {
    type SupportDetail,
    type SupportRow,
    type PlanItemRow,
    type WorklogRow,
    type OutboxRow,
    supportStatusLabel,
    supportStatusClass,
    sourceLabel,
} from '@/components/supports/support';

const props = defineProps<{
    detail: SupportDetail;
}>();

function productLabel(code: string, name: string | null): string {
    return name ? `${code} · ${name}` : code;
}

function formatDate(dateStr: string | null | undefined): string {
    return dateStr ?? '—';
}

function formatTimestamp(ts: string | null | undefined): string {
    return ts ?? '—';
}

function statusBadgeClass(status: string): string {
    return `inline-flex items-center rounded-full px-2 py-0.5 text-[11px] font-medium ${supportStatusClass(status)}`;
}

function hoursText(hours: string): string {
    return `${Number(hours)} jam`;
}
</script>

<template>
    <div class="flex flex-col gap-4">
        <div class="flex flex-col gap-2 sm:flex-row sm:items-center sm:justify-between">
            <div>
                <h1 class="text-2xl font-semibold text-zinc-900 dark:text-zinc-100">
                    Support #{{ detail.capture.id }}
                </h1>
                <p class="text-sm text-zinc-500 dark:text-zinc-400">
                    Dicatat pada {{ formatTimestamp(detail.capture.published_at) }}
                </p>
            </div>

            <div class="flex flex-wrap items-center gap-2">
                <Link
                    v-if="detail.can_edit"
                    :href="`/supports/${detail.capture.id}/edit`"
                    class="rounded-md bg-zinc-900 px-3 py-1.5 text-sm font-medium text-white hover:bg-zinc-700 dark:bg-zinc-100 dark:text-zinc-900 dark:hover:bg-zinc-200"
                >
                    Edit
                </Link>
                <Link
                    href="/supports"
                    class="rounded-md border border-zinc-300 bg-white px-3 py-1.5 text-sm font-medium text-zinc-700 hover:bg-zinc-50 dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-300 dark:hover:bg-zinc-800"
                >
                    Kembali ke daftar
                </Link>
            </div>
        </div>

        <!-- Capture Info -->
        <div
            class="overflow-hidden rounded-lg border border-zinc-200 bg-white shadow-sm dark:border-zinc-800 dark:bg-zinc-900"
        >
            <div class="border-b border-zinc-200 bg-zinc-50 px-4 py-3 dark:border-zinc-800 dark:bg-zinc-800">
                <h2 class="text-sm font-medium uppercase tracking-wide text-zinc-500 dark:text-zinc-400">
                    Informasi Capture
                </h2>
            </div>
            <div class="p-4 space-y-3">
                <dl class="grid grid-cols-1 sm:grid-cols-2 gap-x-4 gap-y-3 text-sm">
                    <div>
                        <dt class="text-zinc-500 dark:text-zinc-400">Status</dt>
                        <dd class="mt-0.5">
                            <span :class="statusBadgeClass(detail.capture.status)">{{
                                supportStatusLabel(detail.capture.status)
                            }}</span>
                        </dd>
                    </div>
                    <div>
                        <dt class="text-zinc-500 dark:text-zinc-400">Sumber</dt>
                        <dd class="mt-0.5">
                            <span
                                class="inline-flex items-center rounded-full px-2 py-0.5 text-[11px] font-medium bg-zinc-100 text-zinc-700 dark:bg-zinc-800 dark:text-zinc-300"
                                >{{ sourceLabel(detail.capture.source) }}</span
                            >
                        </dd>
                    </div>
                    <div>
                        <dt class="text-zinc-500 dark:text-zinc-400">Tanggal kerja</dt>
                        <dd class="mt-0.5 font-mono">{{ formatDate(detail.capture.work_date) }}</dd>
                    </div>
                    <div>
                        <dt class="text-zinc-500 dark:text-zinc-400">Jam</dt>
                        <dd class="mt-0.5">{{ hoursText(detail.capture.hours) }}</dd>
                    </div>
                    <div class="sm:col-span-2">
                        <dt class="text-zinc-500 dark:text-zinc-400">Produk</dt>
                        <dd class="mt-0.5">
                            {{ productLabel(detail.capture.product_code, detail.capture.product_name) }}
                        </dd>
                    </div>
                    <div v-if="detail.capture.module_code" class="sm:col-span-2">
                        <dt class="text-zinc-500 dark:text-zinc-400">Modul</dt>
                        <dd class="mt-0.5 font-mono">{{ detail.capture.module_code }}</dd>
                    </div>
                    <div class="sm:col-span-2">
                        <dt class="text-zinc-500 dark:text-zinc-400">Karyawan</dt>
                        <dd class="mt-0.5">{{ detail.capture.employee_name }}</dd>
                    </div>
                    <div v-if="detail.capture.reported_by" class="sm:col-span-2">
                        <dt class="text-zinc-500 dark:text-zinc-400">Dilaporkan oleh</dt>
                        <dd class="mt-0.5">{{ detail.capture.reported_by }}</dd>
                    </div>
                    <div class="sm:col-span-2">
                        <dt class="text-zinc-500 dark:text-zinc-400">Existing Task ID</dt>
                        <dd class="mt-0.5">
                            <span v-if="detail.capture.existing_task_id" class="font-mono">{{
                                detail.capture.existing_task_id
                            }}</span>
                            <span v-else class="text-zinc-400">—</span>
                        </dd>
                    </div>
                    <div class="sm:col-span-2">
                        <dt class="text-zinc-500 dark:text-zinc-400">Masalah</dt>
                        <dd class="mt-0.5 whitespace-pre-wrap">{{ detail.capture.problem }}</dd>
                    </div>
                    <div v-if="detail.capture.last_error" class="sm:col-span-2">
                        <dt class="text-zinc-500 dark:text-zinc-400">Error terakhir</dt>
                        <dd class="mt-0.5 text-red-600 dark:text-red-400">{{ detail.capture.last_error }}</dd>
                    </div>
                </dl>
            </div>
        </div>

        <!-- Plan Item -->
        <div
            v-if="detail.plan_item"
            class="overflow-hidden rounded-lg border border-zinc-200 bg-white shadow-sm dark:border-zinc-800 dark:bg-zinc-900"
        >
            <div class="border-b border-zinc-200 bg-zinc-50 px-4 py-3 dark:border-zinc-800 dark:bg-zinc-800">
                <h2 class="text-sm font-medium uppercase tracking-wide text-zinc-500 dark:text-zinc-400">
                    Item Plan Terkait
                </h2>
            </div>
            <div class="p-4 space-y-3">
                <dl class="grid grid-cols-1 sm:grid-cols-2 gap-x-4 gap-y-3 text-sm">
                    <div>
                        <dt class="text-zinc-500 dark:text-zinc-400">ID Plan</dt>
                        <dd class="mt-0.5 font-mono">#{{ detail.plan_item.id }}</dd>
                    </div>
                    <div>
                        <dt class="text-zinc-500 dark:text-zinc-400">Tipe</dt>
                        <dd class="mt-0.5">
                            <span
                                v-if="detail.plan_item.is_adhoc"
                                class="inline-flex items-center rounded-full px-1.5 py-0.5 text-[10px] font-medium bg-purple-100 text-purple-800 dark:bg-purple-900/40 dark:text-purple-300"
                            >
                                Adhoc
                            </span>
                            <span v-else class="text-zinc-600 dark:text-zinc-400">Planned</span>
                        </dd>
                    </div>
                    <div>
                        <dt class="text-zinc-500 dark:text-zinc-400">Tanggal eksekusi</dt>
                        <dd class="mt-0.5">{{ formatDate(detail.plan_item.exec_date) }}</dd>
                    </div>
                    <div>
                        <dt class="text-zinc-500 dark:text-zinc-400">Prioritas</dt>
                        <dd class="mt-0.5 capitalize">{{ detail.plan_item.priority }}</dd>
                    </div>
                    <div>
                        <dt class="text-zinc-500 dark:text-zinc-400">Status</dt>
                        <dd class="mt-0.5 capitalize">{{ detail.plan_item.status }}</dd>
                    </div>
                    <div class="sm:col-span-2">
                        <dt class="text-zinc-500 dark:text-zinc-400">Judul</dt>
                        <dd class="mt-0.5">{{ detail.plan_item.title }}</dd>
                    </div>
                </dl>
            </div>
        </div>

        <!-- Worklog -->
        <div
            v-if="detail.worklog"
            class="overflow-hidden rounded-lg border border-zinc-200 bg-white shadow-sm dark:border-zinc-800 dark:bg-zinc-900"
        >
            <div class="border-b border-zinc-200 bg-zinc-50 px-4 py-3 dark:border-zinc-800 dark:bg-zinc-800">
                <h2 class="text-sm font-medium uppercase tracking-wide text-zinc-500 dark:text-zinc-400">
                    Worklog Terkait
                </h2>
            </div>
            <div class="p-4 space-y-3">
                <dl class="grid grid-cols-1 sm:grid-cols-2 gap-x-4 gap-y-3 text-sm">
                    <div>
                        <dt class="text-zinc-500 dark:text-zinc-400">ID Worklog</dt>
                        <dd class="mt-0.5 font-mono">#{{ detail.worklog.id }}</dd>
                    </div>
                    <div>
                        <dt class="text-zinc-500 dark:text-zinc-400">Status</dt>
                        <dd class="mt-0.5">
                            <span :class="statusBadgeClass(detail.worklog.status)">{{
                                supportStatusLabel(detail.worklog.status)
                            }}</span>
                        </dd>
                    </div>
                    <div>
                        <dt class="text-zinc-500 dark:text-zinc-400">Tanggal</dt>
                        <dd class="mt-0.5">{{ formatDate(detail.worklog.work_date) }}</dd>
                    </div>
                    <div>
                        <dt class="text-zinc-500 dark:text-zinc-400">Jam</dt>
                        <dd class="mt-0.5">{{ hoursText(detail.worklog.hours) }}</dd>
                    </div>
                    <div>
                        <dt class="text-zinc-500 dark:text-zinc-400">Percobaan</dt>
                        <dd class="mt-0.5">{{ detail.worklog.attempts }}</dd>
                    </div>
                    <div v-if="detail.worklog.sent_at">
                        <dt class="text-zinc-500 dark:text-zinc-400">Terkirim</dt>
                        <dd class="mt-0.5">{{ formatTimestamp(detail.worklog.sent_at) }}</dd>
                    </div>
                    <div class="sm:col-span-2">
                        <dt class="text-zinc-500 dark:text-zinc-400">Deskripsi</dt>
                        <dd class="mt-0.5 whitespace-pre-wrap">{{ detail.worklog.description }}</dd>
                    </div>
                    <div v-if="detail.worklog.last_error" class="sm:col-span-2">
                        <dt class="text-zinc-500 dark:text-zinc-400">Error</dt>
                        <dd class="mt-0.5 text-red-600 dark:text-red-400">{{ detail.worklog.last_error }}</dd>
                    </div>
                </dl>
            </div>
        </div>

        <!-- Task Link -->
        <div
            v-if="detail.capture.task_external_id"
            class="overflow-hidden rounded-lg border border-zinc-200 bg-white shadow-sm dark:border-zinc-800 dark:bg-zinc-900"
        >
            <div class="border-b border-zinc-200 bg-zinc-50 px-4 py-3 dark:border-zinc-800 dark:bg-zinc-800">
                <h2 class="text-sm font-medium uppercase tracking-wide text-zinc-500 dark:text-zinc-400">
                    Task TaskMgr
                </h2>
            </div>
            <div class="p-4 space-y-3">
                <dl class="grid grid-cols-1 sm:grid-cols-2 gap-x-4 gap-y-3 text-sm">
                    <div>
                        <dt class="text-zinc-500 dark:text-zinc-400">External ID</dt>
                        <dd class="mt-0.5">
                            <a
                                :href="`https://taskmanager.apps.sismedika.com/tasks/${detail.capture.task_external_id}`"
                                target="_blank"
                                rel="noopener noreferrer"
                                class="font-mono text-indigo-600 hover:text-indigo-900 underline"
                            >
                                {{ detail.capture.task_external_id }}
                            </a>
                        </dd>
                    </div>
                    <div v-if="detail.capture.task_title">
                        <dt class="text-zinc-500 dark:text-zinc-400">Judul</dt>
                        <dd class="mt-0.5">{{ detail.capture.task_title }}</dd>
                    </div>
                    <div v-if="detail.capture.published_at">
                        <dt class="text-zinc-500 dark:text-zinc-400">Dipublikasikan</dt>
                        <dd class="mt-0.5">{{ formatTimestamp(detail.capture.published_at) }}</dd>
                    </div>
                </dl>
            </div>
        </div>

        <!-- Status History -->
        <div
            v-if="detail.status_history.length"
            class="overflow-hidden rounded-lg border border-zinc-200 bg-white shadow-sm dark:border-zinc-800 dark:bg-zinc-900"
        >
            <div class="border-b border-zinc-200 bg-zinc-50 px-4 py-3 dark:border-zinc-800 dark:bg-zinc-800">
                <h2 class="text-sm font-medium uppercase tracking-wide text-zinc-500 dark:text-zinc-400">
                    Riwayat Status (Outbox)
                </h2>
            </div>
            <div class="overflow-x-auto">
                <table class="w-full text-xs">
                    <thead
                        class="bg-zinc-50 text-left font-medium uppercase tracking-wide text-zinc-500 dark:bg-zinc-800"
                    >
                        <tr>
                            <th class="px-2 py-1.5">Waktu</th>
                            <th class="px-2 py-1.5">Event</th>
                            <th class="px-2 py-1.5">Status</th>
                            <th class="px-2 py-1.5">Percobaan</th>
                            <th class="px-2 py-1.5">Error</th>
                            <th class="px-2 py-1.5">Next Attempt</th>
                        </tr>
                    </thead>
                    <tbody class="divide-y divide-zinc-200 dark:divide-zinc-800">
                        <tr
                            v-for="row in detail.status_history"
                            :key="row.id"
                            class="hover:bg-zinc-50 dark:hover:bg-zinc-800/50"
                        >
                            <td class="whitespace-nowrap px-2 py-1.5 text-zinc-600 dark:text-zinc-400">
                                {{ row.created_at }}
                            </td>
                            <td class="px-2 py-1.5 font-mono text-zinc-700 dark:text-zinc-300">{{ row.event_type }}</td>
                            <td class="px-2 py-1.5">
                                <span :class="statusBadgeClass(row.status)">{{ supportStatusLabel(row.status) }}</span>
                            </td>
                            <td class="whitespace-nowrap px-2 py-1.5 text-zinc-600 dark:text-zinc-400">
                                {{ row.attempts }}
                            </td>
                            <td class="max-w-[16rem] px-2 py-1.5">
                                <span v-if="row.last_error" class="text-red-600 dark:text-red-400 line-clamp-1">{{
                                    row.last_error
                                }}</span>
                                <span v-else class="text-zinc-400">—</span>
                            </td>
                            <td class="whitespace-nowrap px-2 py-1.5 text-zinc-600 dark:text-zinc-400">
                                {{ row.next_attempt_at ?? '—' }}
                            </td>
                        </tr>
                    </tbody>
                </table>
            </div>
        </div>

        <p v-else class="text-sm text-zinc-500 dark:text-zinc-400 text-center py-4">Belum ada riwayat status.</p>
    </div>
</template>
