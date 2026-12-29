<script setup lang="ts">
import { onMounted, reactive, ref, watch } from 'vue';
import { router } from '@inertiajs/vue3';

interface Estimate {
    id: number;
    hours: string;
    initial_hours?: string;
}

interface EstimateView {
    can_manage: boolean;
    can_estimate: boolean;
    max_hours: number;
    own: Estimate | null;
    worklog_hours: string;
    // The next three are only sent to users who manage estimates.
    lead?: (Estimate & { ai_suggested_hours: string | null }) | null;
    developers?: (Estimate & { name: string })[];
    history?: {
        subject: string;
        old_hours: string | null;
        new_hours: string;
        reason: string | null;
        changed_by: string;
        changed_at: string;
    }[];
}

const props = defineProps<{ externalId: string }>();

const view = ref<EstimateView | null>(null);
const failed = ref(false);
const processing = ref(false);
const errors = ref<string[]>([]);
const ownHours = ref<number | ''>('');
const leadHours = ref<number | ''>('');
const revising = ref<number | null>(null);
const revision = reactive({ hours: '' as number | '', reason: '' });
let latest = 0;

const taskUrl = () => `/tasks/${encodeURIComponent(props.externalId)}`;

async function load() {
    // Guards against a slower earlier response overwriting the task opened last.
    const request = ++latest;
    try {
        const response = await fetch(`${taskUrl()}/estimate`, { headers: { Accept: 'application/json' } });
        if (!response.ok) throw new Error(String(response.status));
        const data: EstimateView = await response.json();
        if (request !== latest) return;
        view.value = data;
        failed.value = false;
    } catch {
        if (request === latest) failed.value = true;
    }
}

function send(method: 'post' | 'put', url: string, data: Record<string, string | number>) {
    errors.value = [];
    router[method](url, data, {
        preserveScroll: true,
        preserveState: true,
        onStart: () => (processing.value = true),
        onFinish: () => (processing.value = false),
        onError: (bag) => (errors.value = Object.values(bag).flat()),
        onSuccess: () => {
            ownHours.value = '';
            leadHours.value = '';
            revising.value = null;
            void load();
        },
    });
}

function saveOwn() {
    if (!confirm('Estimasi tidak bisa diubah sendiri setelah disimpan. Simpan?')) return;
    send('post', `${taskUrl()}/estimate`, { hours: ownHours.value });
}

function startRevision(estimate: Estimate) {
    revising.value = estimate.id;
    revision.hours = Number(estimate.hours);
    revision.reason = '';
    errors.value = [];
}

function saveRevision() {
    send('put', `/task-estimates/${revising.value}`, { hours: revision.hours, reason: revision.reason });
}

onMounted(load);
watch(
    () => props.externalId,
    () => {
        view.value = null;
        revising.value = null;
        errors.value = [];
        void load();
    },
);

const inputClass =
    'rounded border border-zinc-300 bg-white px-2 py-1 text-sm text-zinc-900 dark:border-zinc-700 dark:bg-zinc-800 dark:text-zinc-100';
const buttonClass =
    'rounded-md bg-indigo-600 px-3 py-1 text-sm font-medium text-white hover:bg-indigo-500 disabled:opacity-50';
const linkClass = 'text-xs font-medium text-indigo-600 hover:text-indigo-900 dark:text-indigo-400';
</script>

<template>
    <section class="space-y-2 text-sm" aria-label="Estimasi">
        <h5 class="font-medium text-zinc-700 dark:text-zinc-300">Estimasi (jam)</h5>
        <p v-if="failed" class="text-red-600 dark:text-red-400">Estimasi tidak dapat dimuat.</p>
        <p v-else-if="!view" class="text-zinc-500">Memuat estimasi…</p>
        <template v-else>
            <div v-if="view.can_manage" class="flex flex-wrap items-center gap-2">
                <span class="text-zinc-500">Lead:</span>
                <template v-if="view.lead">
                    <span class="font-medium text-zinc-900 dark:text-zinc-100">{{ view.lead.hours }} jam</span>
                    <span class="text-xs text-zinc-500">
                        awal {{ view.lead.initial_hours
                        }}<template v-if="view.lead.ai_suggested_hours">
                            · saran AI {{ view.lead.ai_suggested_hours }}</template
                        >
                    </span>
                    <button type="button" :class="linkClass" @click="startRevision(view.lead)">Revisi</button>
                </template>
                <template v-else>
                    <span class="text-amber-700 dark:text-amber-400">belum diestimasi Lead</span>
                    <form
                        class="flex items-center gap-2"
                        @submit.prevent="send('post', `${taskUrl()}/lead-estimate`, { hours: leadHours })"
                    >
                        <input
                            v-model="leadHours"
                            type="number"
                            min="0.01"
                            step="0.01"
                            :max="view.max_hours"
                            required
                            aria-label="Estimasi Lead (jam)"
                            class="w-24"
                            :class="inputClass"
                        />
                        <button type="submit" :class="buttonClass" :disabled="processing">Simpan</button>
                    </form>
                </template>
            </div>

            <ul v-if="view.can_manage" class="space-y-1">
                <li v-for="developer in view.developers" :key="developer.id" class="flex flex-wrap items-center gap-2">
                    <span class="text-zinc-500">{{ developer.name }}:</span>
                    <span class="text-zinc-900 dark:text-zinc-100">{{ developer.hours }} jam</span>
                    <span class="text-xs text-zinc-500">awal {{ developer.initial_hours }}</span>
                    <button type="button" :class="linkClass" @click="startRevision(developer)">Revisi</button>
                </li>
                <li v-if="!view.developers?.length" class="text-zinc-500">Belum ada estimasi developer.</li>
            </ul>

            <div v-if="!view.can_manage || view.own || view.can_estimate" class="flex flex-wrap items-center gap-2">
                <span class="text-zinc-500">Estimasi saya:</span>
                <span v-if="view.own" class="font-medium text-zinc-900 dark:text-zinc-100">
                    {{ view.own.hours }} jam <span class="text-xs font-normal text-zinc-500">(terkunci)</span>
                </span>
                <template v-else>
                    <span class="text-amber-700 dark:text-amber-400">belum diestimasi</span>
                    <form v-if="view.can_estimate" class="flex items-center gap-2" @submit.prevent="saveOwn">
                        <input
                            v-model="ownHours"
                            type="number"
                            min="0.01"
                            step="0.01"
                            :max="view.max_hours"
                            required
                            aria-label="Estimasi saya (jam)"
                            class="w-24"
                            :class="inputClass"
                        />
                        <button type="submit" :class="buttonClass" :disabled="processing">Simpan</button>
                    </form>
                </template>
            </div>

            <form v-if="revising !== null" class="flex flex-wrap items-center gap-2" @submit.prevent="saveRevision">
                <input
                    v-model="revision.hours"
                    type="number"
                    min="0.01"
                    step="0.01"
                    :max="view.max_hours"
                    required
                    aria-label="Jam baru"
                    class="w-24"
                    :class="inputClass"
                />
                <input
                    v-model="revision.reason"
                    type="text"
                    maxlength="500"
                    required
                    placeholder="Alasan revisi (wajib)"
                    class="min-w-0 flex-1"
                    :class="inputClass"
                />
                <button type="submit" :class="buttonClass" :disabled="processing">Simpan revisi</button>
                <button type="button" class="text-xs text-zinc-500" @click="revising = null">Batal</button>
            </form>

            <p v-for="message in errors" :key="message" class="text-red-600 dark:text-red-400">{{ message }}</p>

            <p class="text-zinc-500">
                {{ view.can_manage ? 'Total worklog' : 'Worklog saya' }}:
                <span class="text-zinc-900 dark:text-zinc-100">{{ view.worklog_hours }} jam</span>
            </p>

            <ol
                v-if="view.history?.length"
                class="space-y-1 border-l border-zinc-200 pl-3 text-xs text-zinc-500 dark:border-zinc-700"
                aria-label="Riwayat estimasi"
            >
                <li v-for="(entry, index) in view.history" :key="index">
                    {{ entry.subject }}: {{ entry.old_hours ?? '—' }} → {{ entry.new_hours }} jam ·
                    {{ entry.changed_by }} · {{ new Date(entry.changed_at).toLocaleString('id-ID') }}
                    <span v-if="entry.reason" class="block">Alasan: {{ entry.reason }}</span>
                </li>
            </ol>
        </template>
    </section>
</template>
