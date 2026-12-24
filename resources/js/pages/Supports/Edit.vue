<script setup lang="ts">
import { ref } from 'vue';
import { router } from '@inertiajs/vue3';

import { type SupportDetail, sourceLabel, supportStatusLabel } from '@/components/supports/support';

const props = defineProps<{
    detail: SupportDetail;
}>();

const capture = props.detail.capture;

const form = ref({
    problem: capture.problem,
    work_date: capture.work_date,
    hours: capture.hours,
});

const errors = ref<Record<string, string>>({});
const processing = ref(false);

function submit() {
    if (processing.value) return;

    router.put(`/supports/${capture.id}`, form.value, {
        preserveScroll: true,
        onStart: () => {
            processing.value = true;
        },
        onFinish: () => {
            processing.value = false;
        },
        onError: (bag) => {
            errors.value = { ...bag };
        },
    });
}

function goBack() {
    window.history.back();
}

const inputClass =
    'rounded border border-zinc-300 bg-white px-3 py-2 text-zinc-900 dark:border-zinc-700 dark:bg-zinc-800 dark:text-zinc-100 focus:ring-2 focus:ring-zinc-500 focus:border-transparent';
</script>

<template>
    <div class="max-w-2xl mx-auto">
        <div class="mb-6">
            <h1 class="text-2xl font-semibold text-zinc-900 dark:text-zinc-100">Edit Support #{{ capture.id }}</h1>
            <p class="text-sm text-zinc-500 dark:text-zinc-400 mt-1">
                {{ capture.product_name ? `${capture.product_code} · ${capture.product_name}` : capture.product_code }}
                <template v-if="capture.module_code"> · {{ capture.module_code }}</template>
                · {{ sourceLabel(capture.source) }} · {{ supportStatusLabel(capture.status) }}
            </p>
            <p class="mt-1 text-xs text-zinc-500 dark:text-zinc-400">
                Produk, modul, dan sumber tidak bisa diubah. Perubahan ikut memperbarui item plan dan worklog terkait.
            </p>
            <p v-if="detail.worklog?.last_error" class="mt-1 text-sm text-red-600 dark:text-red-400">
                Worklog: {{ detail.worklog.last_error }}
            </p>
        </div>

        <div class="rounded-lg border border-zinc-200 bg-white p-6 shadow-sm dark:border-zinc-800 dark:bg-zinc-900">
            <form @submit.prevent="submit" class="flex flex-col gap-4">
                <label class="flex flex-col gap-1.5 text-sm text-zinc-600 dark:text-zinc-400">
                    Masalah
                    <textarea v-model="form.problem" rows="5" required :class="inputClass" />
                    <span v-if="errors.problem || errors.description" class="text-sm text-red-600 dark:text-red-400">
                        {{ errors.problem ?? errors.description }}
                    </span>
                </label>

                <label class="flex flex-col gap-1.5 text-sm text-zinc-600 dark:text-zinc-400">
                    Tanggal kerja
                    <input v-model="form.work_date" type="date" required :class="inputClass" />
                    <span v-if="errors.work_date" class="text-sm text-red-600 dark:text-red-400">
                        {{ errors.work_date }}
                    </span>
                </label>

                <label class="flex flex-col gap-1.5 text-sm text-zinc-600 dark:text-zinc-400">
                    Jam
                    <input
                        v-model="form.hours"
                        type="number"
                        min="0.01"
                        max="24"
                        step="0.01"
                        required
                        :class="inputClass"
                    />
                    <span v-if="errors.hours" class="text-sm text-red-600 dark:text-red-400">
                        {{ errors.hours }}
                    </span>
                </label>

                <div class="flex gap-3 pt-2">
                    <button
                        type="submit"
                        class="rounded-md bg-zinc-900 px-4 py-2 text-sm font-medium text-white hover:bg-zinc-700 disabled:cursor-not-allowed disabled:opacity-50 dark:bg-zinc-100 dark:text-zinc-900 dark:hover:bg-zinc-200"
                        :disabled="processing"
                    >
                        {{ processing ? 'Menyimpan…' : 'Simpan perubahan' }}
                    </button>
                    <button
                        type="button"
                        class="rounded-md border border-zinc-300 bg-white px-4 py-2 text-sm font-medium text-zinc-700 hover:bg-zinc-50 dark:border-zinc-700 dark:bg-zinc-800 dark:text-zinc-300 dark:hover:bg-zinc-700"
                        @click="goBack"
                    >
                        Batal
                    </button>
                </div>
            </form>
        </div>
    </div>
</template>
