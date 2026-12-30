<script setup lang="ts">
import { Link, useForm } from '@inertiajs/vue3';
import { nextTick, ref } from 'vue';

import ConfirmDialog from '@/components/leave/ConfirmDialog.vue';
import DateInput from '@/components/ui/DateInput.vue';

interface Holiday {
    id: number;
    date: string;
    name: string;
}

defineProps<{ year: number; holidays: Holiday[] }>();

const form = useForm({ date: '', name: '' });
const editing = ref<Holiday | null>(null);
const formTitle = ref<HTMLElement | null>(null);

function reset() {
    editing.value = null;
    form.date = '';
    form.name = '';
    form.clearErrors();
}

async function edit(holiday: Holiday) {
    editing.value = holiday;
    form.date = holiday.date;
    form.name = holiday.name;
    form.clearErrors();
    await nextTick();
    formTitle.value?.focus();
}

function save() {
    form.clearErrors();
    if (!form.date) form.setError('date', 'Isi tanggal, contoh 25/12/2026');
    if (!form.name.trim()) form.setError('name', 'Wajib diisi');
    if (form.hasErrors) return;
    const options = { preserveScroll: true, onSuccess: reset };
    if (editing.value) form.put(`/holidays/${editing.value.id}`, options);
    else form.post('/holidays', options);
}

const target = ref<Holiday | null>(null);
const asking = ref(false);
const removal = useForm({});

function askRemove(holiday: Holiday) {
    target.value = holiday;
    asking.value = true;
}

function remove() {
    const holiday = target.value;
    if (!holiday || removal.processing) return;
    removal.delete(`/holidays/${holiday.id}`, {
        preserveScroll: true,
        onSuccess: () => {
            if (editing.value?.id === holiday.id) reset();
        },
        onFinish: () => (asking.value = false),
    });
}

function format(iso: string, options: Intl.DateTimeFormatOptions): string {
    const [y, m, d] = iso.split('-').map(Number);
    return new Date(y, m - 1, d).toLocaleDateString('id-ID', options);
}
const longDate = (iso: string) => format(iso, { day: 'numeric', month: 'long', year: 'numeric' });

const surface = 'rounded-3xl bg-white p-4 shadow-sm sm:p-6 dark:bg-zinc-900';
const focusRing = 'focus-visible:ring-2 focus-visible:ring-indigo-600 focus-visible:outline-none';
const round = [
    'inline-flex h-11 w-11 items-center justify-center rounded-full text-zinc-700 transition-colors hover:bg-zinc-100 dark:text-zinc-300 dark:hover:bg-zinc-800',
    focusRing,
];
const quiet = [
    'min-h-11 rounded-full px-4 text-sm font-medium text-zinc-700 transition-colors hover:bg-zinc-100 dark:text-zinc-300 dark:hover:bg-zinc-800',
    focusRing,
];
const label = 'mb-1.5 block text-sm font-medium text-zinc-700 dark:text-zinc-300';
const field = (invalid: boolean) => [
    'h-11 w-full rounded-xl border bg-white px-3 text-base text-zinc-900 focus:ring-2 focus:ring-indigo-600 focus:outline-none sm:text-sm dark:bg-neutral-900 dark:text-zinc-100',
    invalid ? 'border-red-600' : 'border-zinc-300 dark:border-zinc-700',
];
const errorText = 'mt-1.5 text-sm text-red-700 dark:text-red-400';
</script>

<template>
    <div class="flex flex-col gap-6">
        <div>
            <h1 class="text-2xl font-semibold text-zinc-900 dark:text-zinc-100">Master Holiday</h1>
            <p class="mt-1 text-sm text-zinc-600 dark:text-zinc-400">
                Tanggal merah di sini tidak dihitung sebagai hari cuti dan dilewati saat menentukan tanggal masuk kerja.
            </p>
        </div>

        <div class="grid items-start gap-6 lg:grid-cols-[20rem_minmax(0,1fr)]">
            <form :class="[surface, 'flex flex-col gap-4']" novalidate @submit.prevent="save">
                <h2
                    ref="formTitle"
                    tabindex="-1"
                    class="text-lg font-semibold text-zinc-900 outline-none dark:text-zinc-100"
                >
                    {{ editing ? 'Ubah tanggal merah' : 'Tambah tanggal merah' }}
                </h2>
                <div>
                    <label for="holiday-date" :class="label">Tanggal</label>
                    <DateInput
                        variant="plain"
                        id="holiday-date"
                        v-model="form.date"
                        :class="field(!!form.errors.date)"
                        :aria-invalid="!!form.errors.date"
                        :aria-describedby="form.errors.date ? 'holiday-date-error' : undefined"
                    />
                    <p v-if="form.errors.date" id="holiday-date-error" role="alert" :class="errorText">
                        {{ form.errors.date }}
                    </p>
                </div>
                <div>
                    <label for="holiday-name" :class="label">Keterangan</label>
                    <input
                        id="holiday-name"
                        v-model="form.name"
                        type="text"
                        maxlength="255"
                        autocomplete="off"
                        placeholder="Contoh: Hari Raya Natal"
                        :class="field(!!form.errors.name)"
                        :aria-invalid="!!form.errors.name"
                        :aria-describedby="form.errors.name ? 'holiday-name-error' : undefined"
                    />
                    <p v-if="form.errors.name" id="holiday-name-error" role="alert" :class="errorText">
                        {{ form.errors.name }}
                    </p>
                </div>
                <div class="flex justify-end gap-2">
                    <button v-if="editing" type="button" :class="quiet" @click="reset">Batal</button>
                    <button
                        type="submit"
                        :disabled="form.processing"
                        class="min-h-11 rounded-full bg-indigo-600 px-5 text-sm font-semibold text-white transition-colors hover:bg-indigo-700 focus-visible:ring-offset-2 disabled:opacity-60"
                        :class="focusRing"
                    >
                        {{ form.processing ? 'Menyimpan…' : editing ? 'Simpan' : 'Tambah' }}
                    </button>
                </div>
            </form>

            <section :class="surface" aria-labelledby="holiday-year">
                <div class="flex items-center justify-between gap-2">
                    <h2 id="holiday-year" class="text-lg font-semibold text-zinc-900 dark:text-zinc-100">
                        Tahun {{ year }}
                        <span class="ml-1 text-sm font-normal text-zinc-500">{{ holidays.length }} tanggal</span>
                    </h2>
                    <div class="flex gap-1">
                        <Link
                            :href="`/holidays?year=${year - 1}`"
                            preserve-state
                            :class="round"
                            aria-label="Tahun sebelumnya"
                        >
                            <svg viewBox="0 0 24 24" class="h-5 w-5" fill="none" stroke="currentColor" stroke-width="2">
                                <path d="M15 5l-7 7 7 7" stroke-linecap="round" stroke-linejoin="round" />
                            </svg>
                        </Link>
                        <Link
                            :href="`/holidays?year=${year + 1}`"
                            preserve-state
                            :class="round"
                            aria-label="Tahun berikutnya"
                        >
                            <svg viewBox="0 0 24 24" class="h-5 w-5" fill="none" stroke="currentColor" stroke-width="2">
                                <path d="M9 5l7 7-7 7" stroke-linecap="round" stroke-linejoin="round" />
                            </svg>
                        </Link>
                    </div>
                </div>

                <p v-if="!holidays.length" class="mt-4 text-sm text-zinc-600 dark:text-zinc-400">
                    Belum ada tanggal merah untuk {{ year }}.
                </p>
                <ul v-else class="mt-2 divide-y divide-zinc-100 dark:divide-zinc-800">
                    <li v-for="holiday in holidays" :key="holiday.id" class="flex flex-wrap items-center gap-x-4 py-2">
                        <div class="min-w-0 flex-1 text-sm">
                            <p class="font-medium break-words text-zinc-900 dark:text-zinc-100">{{ holiday.name }}</p>
                            <p class="text-red-700 dark:text-red-400">
                                {{ format(holiday.date, { weekday: 'long' }) }}, {{ longDate(holiday.date) }}
                            </p>
                        </div>
                        <div class="flex">
                            <button
                                type="button"
                                :class="quiet"
                                :aria-label="`Ubah ${holiday.name}`"
                                @click="edit(holiday)"
                            >
                                Ubah
                            </button>
                            <button
                                type="button"
                                class="min-h-11 rounded-full px-4 text-sm font-medium text-red-700 transition-colors hover:bg-red-50 dark:text-red-400 dark:hover:bg-red-950/50"
                                :class="focusRing"
                                :aria-label="`Hapus ${holiday.name}`"
                                @click="askRemove(holiday)"
                            >
                                Hapus
                            </button>
                        </div>
                    </li>
                </ul>
            </section>
        </div>

        <ConfirmDialog
            :open="asking"
            title="Hapus tanggal merah?"
            confirm-label="Hapus"
            busy-label="Menghapus…"
            :busy="removal.processing"
            danger
            @confirm="remove"
            @close="asking = false"
        >
            <template v-if="target">
                {{ target.name }}, {{ longDate(target.date) }}, akan dihitung lagi sebagai hari biasa.
            </template>
        </ConfirmDialog>
    </div>
</template>
