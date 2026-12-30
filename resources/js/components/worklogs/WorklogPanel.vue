<script setup lang="ts">
import { computed, reactive, ref } from 'vue';
import { Link, router } from '@inertiajs/vue3';

import {
    canResend,
    hoursText,
    needsDecision,
    todayIso,
    worklogStatusClass,
    worklogStatusLabel,
    type WorklogEntryRow,
} from './worklog';
import DateInput from '@/components/ui/DateInput.vue';
import FormField from '@/components/ui/FormField.vue';
import BaseInput from '@/components/ui/BaseInput.vue';
import BaseTextarea from '@/components/ui/BaseTextarea.vue';

const props = defineProps<{
    externalId: string;
    sessionReady: boolean;
    entries: WorklogEntryRow[];
    currentEmployeeId?: number;
}>();

const form = reactive({
    work_date: todayIso(),
    hours: '1',
    description: '',
});

const errors = reactive<Record<string, string[]>>({});
const processing = ref(false);
const lastSubmitted = ref<{ work_date: string; hours: string } | null>(null);
const showAll = ref(false);

const taskEntries = computed(() => props.entries.filter((entry) => entry.task_external_id === props.externalId));
const latest = computed<WorklogEntryRow | null>(() => taskEntries.value[0] ?? null);
const recent = computed(() => taskEntries.value.slice(0, 5));
const myEntries = computed(() =>
    taskEntries.value.filter((e) => props.currentEmployeeId && e.employee_id === props.currentEmployeeId),
);
const displayEntries = computed(() => (showAll.value ? taskEntries.value : recent.value));

function clearErrors() {
    for (const key of Object.keys(errors)) delete errors[key];
}

function prefillFromLatest() {
    if (latest.value) {
        form.work_date = latest.value.work_date;
        form.hours = latest.value.hours;
    } else if (lastSubmitted.value) {
        form.work_date = lastSubmitted.value.work_date;
        form.hours = lastSubmitted.value.hours;
    }
}

function submit(keepOpen = false) {
    if (!props.sessionReady || processing.value) return;

    router.post(
        `/tasks/${encodeURIComponent(props.externalId)}/worklogs`,
        { work_date: form.work_date, hours: form.hours, description: form.description },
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
                lastSubmitted.value = { work_date: form.work_date, hours: form.hours };
                form.description = '';
                if (!keepOpen) {
                    form.hours = '1';
                }
                prefillFromLatest();
            },
            onError: (bag) => {
                clearErrors();
                Object.assign(errors, bag);
            },
        },
    );
}

function isMine(entry: WorklogEntryRow): boolean {
    return !!props.currentEmployeeId && entry.employee_id === props.currentEmployeeId;
}

function resolveEntry(entry: WorklogEntryRow, resolution: 'already_exists' | 'resend') {
    router.post(`/worklogs/${entry.id}/resolve`, { resolution }, { preserveScroll: true });
}

function handleKeydown(e: KeyboardEvent) {
    if ((e.ctrlKey || e.metaKey) && e.key === 'Enter') {
        e.preventDefault();
        submit(true);
    }
}
</script>

<template>
    <div class="mt-4 border-t border-zinc-200 pt-4 dark:border-zinc-800">
        <div class="flex items-center justify-between gap-2">
            <h3 class="text-sm font-semibold text-zinc-900 dark:text-zinc-100">Catat worklog</h3>
            <span
                v-if="latest"
                class="inline-flex items-center rounded-full px-2 py-0.5 text-[11px] font-medium"
                :class="worklogStatusClass(latest.status)"
            >
                {{ worklogStatusLabel(latest.status) }}
            </span>
        </div>

        <p
            v-if="!sessionReady"
            class="mt-2 rounded-xl border border-amber-200 bg-amber-50 px-3 py-2.5 text-xs text-amber-800 dark:border-amber-900 dark:bg-amber-950 dark:text-amber-300"
        >
            Sesi TaskMgr tidak ada atau sudah kedaluwarsa. Worklog tetap bisa dicatat dan akan terkirim setelah masuk
            ulang:
            <Link href="/logout" method="post" as="button" class="ml-1 font-semibold underline">Masuk ulang</Link>
        </p>

        <form class="mt-2 flex flex-col gap-2" @submit.prevent="() => submit(false)" @keydown="handleKeydown">
            <FormField label="Deskripsi" :error="errors.description">
                <BaseTextarea
                    v-model="form.description"
                    rows="2"
                    placeholder="Apa yang dikerjakan?"
                    :disabled="!sessionReady"
                />
            </FormField>

            <div class="flex gap-2">
                <FormField label="Tanggal" :error="errors.work_date" class="flex-1">
                    <DateInput v-model="form.work_date" :disabled="!sessionReady" />
                </FormField>

                <FormField label="Jam" class="w-24" :error="errors.hours">
                    <BaseInput
                        v-model="form.hours"
                        type="number"
                        min="0.01"
                        max="24"
                        step="0.01"
                        :disabled="!sessionReady"
                    />
                </FormField>
            </div>

            <div class="flex gap-2">
                <button type="submit" class="ui-btn ui-btn-primary self-start" :disabled="!sessionReady || processing">
                    {{ processing ? 'Mengirim…' : 'Kirim worklog' }}
                </button>
                <button
                    type="button"
                    class="ui-btn ui-btn-secondary self-start"
                    :disabled="!sessionReady || processing"
                    @click="submit(true)"
                    title="Ctrl+Enter"
                >
                    Kirim & tambah lagi
                </button>
            </div>

            <p class="text-[10px] text-zinc-400 dark:text-zinc-500">Tip: Ctrl+Enter = kirim & siap entry berikutnya</p>
        </form>

        <div v-if="taskEntries.length" class="mt-3">
            <div class="flex items-center justify-between gap-2">
                <h4 class="text-xs font-medium uppercase tracking-wide text-zinc-500 dark:text-zinc-400">
                    Riwayat task ini
                </h4>
                <div class="flex items-center gap-2">
                    <label class="flex items-center gap-1 text-xs text-zinc-500 dark:text-zinc-400">
                        <input
                            type="checkbox"
                            v-model="showAll"
                            class="rounded border-zinc-300 text-indigo-600 focus:ring-indigo-600"
                        />
                        Lihat semua ({{ taskEntries.length }})
                    </label>
                    <label
                        v-if="props.currentEmployeeId && myEntries.length"
                        class="flex items-center gap-1 text-xs text-zinc-500 dark:text-zinc-400"
                    >
                        <input
                            type="checkbox"
                            :checked="showAll"
                            @change="showAll = ($event.target as HTMLInputElement).checked"
                            class="rounded border-zinc-300 text-indigo-600 focus:ring-indigo-600"
                        />
                        Hanya milik saya ({{ myEntries.length }})
                    </label>
                </div>
            </div>
            <ul class="mt-1 divide-y divide-zinc-100 text-xs dark:divide-zinc-800">
                <li
                    v-for="entry in displayEntries"
                    :key="entry.id"
                    class="flex items-start justify-between gap-2 py-1.5"
                >
                    <div>
                        <p class="text-zinc-700 dark:text-zinc-300">{{ entry.description }}</p>
                        <p class="text-zinc-500 dark:text-zinc-400">
                            {{ entry.work_date }} · {{ hoursText(entry.hours) }}
                            <span v-if="entry.employee_name" class="ml-2 text-zinc-400 dark:text-zinc-500"
                                >— {{ entry.employee_name }}</span
                            >
                            <span v-if="entry.last_error" class="text-red-600 dark:text-red-400"
                                >· {{ entry.last_error }}</span
                            >
                        </p>
                    </div>
                    <span
                        class="shrink-0 rounded-full px-2 py-0.5 text-[11px] font-medium"
                        :class="worklogStatusClass(entry.status)"
                    >
                        {{ worklogStatusLabel(entry.status) }}
                    </span>
                    <div v-if="isMine(entry) && needsDecision(entry.status)" class="ml-2 flex shrink-0 gap-1">
                        <button
                            type="button"
                            class="ui-btn ui-btn-sm ui-btn-secondary"
                            @click="resolveEntry(entry, 'already_exists')"
                        >
                            Sudah ada
                        </button>
                        <button
                            v-if="canResend(entry.status)"
                            type="button"
                            class="ui-btn ui-btn-sm ui-btn-secondary"
                            :disabled="!sessionReady"
                            @click="resolveEntry(entry, 'resend')"
                        >
                            Kirim ulang
                        </button>
                    </div>
                    <a
                        v-if="entry.status === 'queued'"
                        :href="`/worklogs/${entry.id}/edit`"
                        class="ml-2 text-xs text-zinc-500 hover:text-zinc-700 dark:text-zinc-400 dark:hover:text-zinc-200 underline"
                    >
                        Edit
                    </a>
                </li>
            </ul>
        </div>
    </div>
</template>
