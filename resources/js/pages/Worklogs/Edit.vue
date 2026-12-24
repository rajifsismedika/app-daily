<script setup lang="ts">
import { ref } from 'vue';
import { router } from '@inertiajs/vue3';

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

const inputClass =
    'rounded border border-zinc-300 bg-white px-3 py-2 text-zinc-900 dark:border-zinc-700 dark:bg-zinc-800 dark:text-zinc-100 focus:ring-2 focus:ring-zinc-500 focus:border-transparent';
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

        <div class="rounded-lg border border-zinc-200 bg-white p-6 shadow-sm dark:border-zinc-800 dark:bg-zinc-900">
            <form @submit.prevent="submit" class="flex flex-col gap-4">
                <label class="flex flex-col gap-1.5 text-sm text-zinc-600 dark:text-zinc-400">
                    Tanggal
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

                <label class="flex flex-col gap-1.5 text-sm text-zinc-600 dark:text-zinc-400">
                    Deskripsi
                    <textarea
                        v-model="form.description"
                        rows="4"
                        :class="inputClass"
                        placeholder="Apa yang dikerjakan?"
                    />
                    <span v-if="errors.description" class="text-sm text-red-600 dark:text-red-400">
                        {{ errors.description }}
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
