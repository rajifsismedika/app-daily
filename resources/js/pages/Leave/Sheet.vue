<script setup lang="ts">
import { Link, router } from '@inertiajs/vue3';
import { computed, onBeforeUnmount, onMounted, ref } from 'vue';

interface Editor {
    destroyEditor(): void;
}

declare global {
    interface Window {
        DocsAPI?: { DocEditor: new (id: string, config: object) => Editor };
    }
}

const props = defineProps<{
    editor: object;
    server_url: string;
    sheet: {
        id: number;
        leave_request_id: number | null;
        replacement_email: string;
        supervisor_email: string;
        revision: number;
        error: string | null;
    };
}>();

const inputClass =
    'w-full rounded-md border border-zinc-300 bg-white px-3 py-2 text-sm text-zinc-900 focus:outline-none focus:ring-2 focus:ring-indigo-500 dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-100';
const label = 'mb-1 block text-xs font-medium text-zinc-600 dark:text-zinc-400';

const replacementEmail = ref(props.sheet.replacement_email);
const supervisorEmail = ref(props.sheet.supervisor_email);
const waitingFor = ref<number | null>(null);
const problem = ref('');

const errors = computed(() => props.sheet.error?.split('\n') ?? []);
const saving = computed(() => waitingFor.value !== null && props.sheet.revision <= waitingFor.value);
const saved = computed(
    () => waitingFor.value !== null && !saving.value && !props.sheet.error && props.sheet.leave_request_id,
);

let editor: Editor | null = null;
let timer: number | undefined;

function loadApi(): Promise<void> {
    if (window.DocsAPI) return Promise.resolve();
    return new Promise((resolve, reject) => {
        const script = document.createElement('script');
        script.src = `${props.server_url.replace(/\/$/, '')}/web-apps/apps/api/documents/api.js`;
        script.onload = () => resolve();
        script.onerror = () => {
            script.remove();
            reject(new Error('unreachable'));
        };
        document.head.appendChild(script);
    });
}

onMounted(async () => {
    try {
        await loadApi();
        editor = new window.DocsAPI!.DocEditor('leave-editor', { ...props.editor, width: '100%', height: '100%' });
    } catch {
        problem.value = 'Editor Excel tidak bisa dimuat. Pastikan server OnlyOffice jalan, lalu muat ulang.';
    }
});

onBeforeUnmount(() => {
    window.clearTimeout(timer);
    editor?.destroyEditor();
});

function poll(tries: number) {
    if (!saving.value) return;
    if (tries === 0) {
        waitingFor.value = null;
        problem.value = 'Server OnlyOffice belum mengirim hasil simpan. Coba lagi.';
        return;
    }
    timer = window.setTimeout(() => router.reload({ only: ['sheet'], onFinish: () => poll(tries - 1) }), 1500);
}

function save() {
    if (saving.value) return;
    problem.value = '';
    waitingFor.value = props.sheet.revision;
    router.put(
        `/leave/sheets/${props.sheet.id}`,
        { replacement_email: replacementEmail.value, supervisor_email: supervisorEmail.value },
        {
            preserveScroll: true,
            preserveState: true,
            onSuccess: () => poll(20),
            onError: () => (waitingFor.value = null),
        },
    );
}
</script>

<template>
    <div class="flex flex-col gap-4">
        <div>
            <Link href="/leave" class="text-xs text-indigo-600 hover:underline dark:text-indigo-400">← Cuti</Link>
            <h1 class="text-2xl font-semibold text-zinc-900 dark:text-zinc-100">Isi Form Cuti</h1>
            <p class="text-sm text-zinc-500">
                Ketik di kotak isian pada kedua sheet (tulis <b>v</b> untuk centang, tanggal seperti
                <b>4 Januari 2027</b>). Tekan Enter di sel terakhir, lalu Simpan.
            </p>
        </div>

        <section
            class="grid gap-3 rounded-lg border border-zinc-200 bg-white p-4 shadow-sm sm:grid-cols-[1fr_1fr_auto] dark:border-zinc-800 dark:bg-zinc-900"
        >
            <div>
                <label :class="label" for="s-repl">Email karyawan pengganti</label>
                <input id="s-repl" v-model="replacementEmail" type="email" :class="inputClass" />
            </div>
            <div>
                <label :class="label" for="s-sup">Email atasan</label>
                <input id="s-sup" v-model="supervisorEmail" type="email" :class="inputClass" />
            </div>
            <div class="flex items-end">
                <button
                    type="button"
                    class="rounded-md bg-indigo-600 px-4 py-2 text-sm font-semibold text-white hover:bg-indigo-500 disabled:opacity-50"
                    :disabled="saving"
                    @click="save"
                >
                    {{ saving ? 'Menyimpan…' : 'Simpan' }}
                </button>
            </div>
        </section>

        <p v-if="problem" class="text-sm text-red-600">{{ problem }}</p>
        <ul v-if="errors.length && !saving" class="list-inside list-disc text-sm text-red-600">
            <li v-for="message in errors" :key="message">{{ message }}</li>
        </ul>
        <p v-if="saved" class="text-sm text-emerald-700 dark:text-emerald-400">
            Draf tersimpan.
            <Link :href="`/leave/${sheet.leave_request_id}`" class="font-semibold underline">
                Lanjut konfirmasi &amp; tanda tangan
            </Link>
        </p>

        <div class="h-[80vh] overflow-hidden rounded-lg border border-zinc-200 dark:border-zinc-800">
            <div id="leave-editor"></div>
        </div>
    </div>
</template>
