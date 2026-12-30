<script setup lang="ts">
import { ref } from 'vue';
import { router } from '@inertiajs/vue3';
import DateInput from '@/components/ui/DateInput.vue';
import FormField from '@/components/ui/FormField.vue';
import BaseInput from '@/components/ui/BaseInput.vue';
import BaseTextarea from '@/components/ui/BaseTextarea.vue';

const props = defineProps<{
    entry: {
        id: number;
        work_date: string;
        hours: string;
        description: string;
        status: string;
        attempts: number;
        last_error: string | null;
        sent_at: string | null;
    };
}>();

const form = ref({
    work_date: props.entry.work_date,
    hours: props.entry.hours,
    description: props.entry.description,
});

const errors = ref<Record<string, string>>({});
const processing = ref(false);

function submit() {
    if (processing.value) return;

    router.put(`/worklogs/${props.entry.id}`, form.value, {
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
            <h1 class="text-2xl font-semibold text-zinc-900 dark:text-zinc-100">Edit Worklog</h1>
            <p class="text-sm text-zinc-500 dark:text-zinc-400 mt-1">
                Status: {{ entry.status }} · Percobaan: {{ entry.attempts }}
                <template v-if="entry.sent_at"> · Terkirim: {{ entry.sent_at }}</template>
            </p>
            <p v-if="entry.last_error" class="mt-1 text-sm text-red-600 dark:text-red-400">
                {{ entry.last_error }}
            </p>
            <p v-if="entry.status === 'sent'" class="mt-1 text-xs text-zinc-500 dark:text-zinc-400">
                Perubahan langsung dikirim ke TaskMgr; bila TaskMgr tidak terjangkau, perubahan tetap tersimpan dan
                dikirim ulang otomatis.
            </p>
        </div>

        <div class="ui-card p-6">
            <form @submit.prevent="submit" class="flex flex-col gap-4">
                <FormField label="Tanggal" :error="errors.work_date">
                    <DateInput v-model="form.work_date" required />
                </FormField>

                <FormField label="Jam" :error="errors.hours">
                    <BaseInput v-model="form.hours" type="number" min="0.01" max="24" step="0.01" required />
                </FormField>

                <FormField label="Deskripsi" :error="errors.description">
                    <BaseTextarea v-model="form.description" rows="4" placeholder="Apa yang dikerjakan?" />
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
