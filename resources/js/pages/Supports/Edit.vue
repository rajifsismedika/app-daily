<script setup lang="ts">
import { ref } from 'vue';
import { router } from '@inertiajs/vue3';

import { type SupportDetail, sourceLabel, supportStatusLabel } from '@/components/supports/support';
import DateInput from '@/components/ui/DateInput.vue';
import FormField from '@/components/ui/FormField.vue';
import BaseInput from '@/components/ui/BaseInput.vue';
import BaseTextarea from '@/components/ui/BaseTextarea.vue';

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

        <div class="ui-card p-6">
            <form @submit.prevent="submit" class="flex flex-col gap-4">
                <FormField label="Masalah" :error="errors.problem ?? errors.description">
                    <BaseTextarea v-model="form.problem" rows="5" required />
                </FormField>

                <FormField label="Tanggal kerja" :error="errors.work_date">
                    <DateInput v-model="form.work_date" required />
                </FormField>

                <FormField label="Jam" :error="errors.hours">
                    <BaseInput v-model="form.hours" type="number" min="0.01" max="24" step="0.01" required />
                </FormField>

                <div class="flex gap-3 pt-2">
                    <button type="submit" class="ui-btn ui-btn-primary" :disabled="processing">
                        {{ processing ? 'Menyimpan…' : 'Simpan perubahan' }}
                    </button>
                    <button type="button" class="ui-btn ui-btn-secondary" @click="goBack">Batal</button>
                </div>
            </form>
        </div>
    </div>
</template>
