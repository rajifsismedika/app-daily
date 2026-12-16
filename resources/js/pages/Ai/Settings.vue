<script setup lang="ts">
import { ref, reactive, computed, toRefs, onMounted, watch } from 'vue';
import { router, usePage } from '@inertiajs/vue3';

import BaseInput from '@/components/ui/BaseInput.vue';
import BaseButton from '@/components/ui/BaseButton.vue';

interface AiConfig {
    id: number;
    base_url: string;
    model: string;
    is_active: boolean;
    masked_api_key: string;
}

interface TestResult {
    ok: boolean;
    via?: string;
    models?: string[];
    count?: number;
    error?: string;
}

interface PageProps {
    config: AiConfig;
    can: {
        roles: string[];
    };
    success?: string;
    error?: string;
    [key: string]: unknown;
}

const props = defineProps<PageProps>();

const page = usePage<PageProps>();

const isLead = computed(() => page.props.can.roles.includes('lead'));

const formState = reactive({
    base_url: props.config.base_url || 'https://api.openai.com/v1',
    api_key: '',
    model: props.config.model || 'gpt-4o',
});

const { base_url, api_key, model } = toRefs(formState);

const showApiKey = ref(false);
const testing = ref(false);
const testResult = ref<TestResult | null>(null);
const saving = ref(false);
const errors = ref<Record<string, string>>({});

// Sync formState with props.config when it changes (e.g. after Inertia redirect)
watch(
    () => props.config,
    (newConfig) => {
        if (newConfig) {
            formState.base_url = newConfig.base_url || 'https://api.openai.com/v1';
            formState.model = newConfig.model || 'gpt-4o';
            // Don't overwrite api_key - user needs to re-enter if they want to change it
        }
    },
    { deep: true, immediate: true },
);

function getCsrfToken(): string {
    // Read XSRF-TOKEN cookie (set by Laravel on every web response)
    const match = document.cookie.match(/XSRF-TOKEN=([^;]+)/);
    return match ? decodeURIComponent(match[1]) : '';
}

function clearErrors() {
    errors.value = {};
    testResult.value = null;
}

function handleSave() {
    clearErrors();
    saving.value = true;

    router.post('/ai/settings', formState, {
        preserveScroll: true,
        onSuccess: () => {
            testResult.value = { ok: true, via: 'saved', models: [], count: 0 };
        },
        onError: (err) => {
            if (err.errors) {
                errors.value = err.errors as unknown as Record<string, string>;
            }
        },
        onFinish: () => {
            saving.value = false;
        },
    });
}

async function handleTest() {
    clearErrors();
    testing.value = true;

    try {
        const response = await fetch('/ai/test', {
            method: 'POST',
            headers: {
                'Content-Type': 'application/json',
                Accept: 'application/json',
                'X-XSRF-TOKEN': getCsrfToken(),
            },
            credentials: 'same-origin',
            body: JSON.stringify({}),
        });

        const data: TestResult = await response.json();
        testResult.value = data;
    } catch {
        testResult.value = { ok: false, error: 'Gagal menguji koneksi' };
    } finally {
        testing.value = false;
    }
}

function getTestResultClass(): string {
    if (!testResult.value) return '';
    return testResult.value.ok
        ? 'bg-emerald-50 text-emerald-800 dark:bg-emerald-900/30 dark:text-emerald-400'
        : 'bg-red-50 text-red-800 dark:bg-red-900/30 dark:text-red-400';
}

function getTestResultIcon(): string {
    if (!testResult.value) return '';
    return testResult.value.ok
        ? '<svg class="w-5 h-5" fill="none" stroke="currentColor" viewBox="0 0 24 24"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M5 13l4 4L19 7"/></svg>'
        : '<svg class="w-5 h-5" fill="none" stroke="currentColor" viewBox="0 0 24 24"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M6 18L18 6M6 6l12 12"/></svg>';
}
</script>

<template>
    <div class="flex flex-col gap-6 max-w-3xl">
        <div class="flex flex-col sm:flex-row sm:items-center sm:justify-between gap-4">
            <h1 class="text-2xl font-semibold text-zinc-900 dark:text-zinc-100">Pengaturan AI</h1>
        </div>

        <!-- Flash Messages -->
        <div
            v-if="$page.props.success"
            class="rounded-lg bg-emerald-50 p-4 text-emerald-800 dark:bg-emerald-900/30 dark:text-emerald-400"
        >
            {{ $page.props.success }}
        </div>
        <div
            v-if="$page.props.error"
            class="rounded-lg bg-red-50 p-4 text-red-800 dark:bg-red-900/30 dark:text-red-400"
        >
            {{ $page.props.error }}
        </div>

        <!-- Configuration Form -->
        <div class="rounded-lg border border-zinc-200 bg-white p-6 shadow-sm dark:border-zinc-800 dark:bg-zinc-900">
            <h2 class="text-lg font-medium text-zinc-900 dark:text-zinc-100 mb-6">Konfigurasi AI</h2>

            <div class="space-y-4">
                <div>
                    <label class="block text-sm font-medium text-zinc-700 dark:text-zinc-300 mb-1"> Base URL </label>
                    <BaseInput
                        v-model="base_url"
                        type="url"
                        placeholder="https://api.openai.com/v1"
                        :disabled="saving"
                    />
                    <p v-if="errors.base_url" class="mt-1 text-sm text-red-600 dark:text-red-400">
                        {{ errors.base_url }}
                    </p>
                </div>

                <div>
                    <label class="block text-sm font-medium text-zinc-700 dark:text-zinc-300 mb-1"> API Key </label>
                    <div class="relative">
                        <BaseInput
                            :type="showApiKey ? 'text' : 'password'"
                            v-model="api_key"
                            placeholder="Masukkan API key (tersembunyi untuk keamanan)"
                            :disabled="saving"
                            class="pr-12"
                        />
                        <button
                            type="button"
                            @click="showApiKey = !showApiKey"
                            class="absolute right-3 top-1/2 -translate-y-1/2 text-zinc-500 hover:text-zinc-700 dark:text-zinc-400 dark:hover:text-zinc-200"
                            :disabled="saving"
                        >
                            <span v-if="showApiKey">Sembunyikan</span>
                            <span v-else>Tampilkan</span>
                        </button>
                    </div>
                    <p v-if="errors.api_key" class="mt-1 text-sm text-red-600 dark:text-red-400">
                        {{ errors.api_key }}
                    </p>
                    <p class="mt-1 text-xs text-zinc-500 dark:text-zinc-400">
                        API key disimpan terenkripsi. Kosongkan jika tidak ingin mengubah.
                    </p>
                </div>

                <div>
                    <label class="block text-sm font-medium text-zinc-700 dark:text-zinc-300 mb-1"> Model </label>
                    <BaseInput v-model="model" placeholder="gpt-4o" :disabled="saving" />
                    <p v-if="errors.model" class="mt-1 text-sm text-red-600 dark:text-red-400">{{ errors.model }}</p>
                </div>

                <div class="flex gap-3 pt-4 border-t border-zinc-200 dark:border-zinc-800">
                    <BaseButton type="button" variant="primary" @click="handleSave" :disabled="saving">
                        {{ saving ? 'Menyimpan…' : 'Simpan' }}
                    </BaseButton>
                    <BaseButton type="button" variant="secondary" @click="handleTest" :disabled="testing || saving">
                        {{ testing ? 'Menguji…' : 'Test Koneksi' }}
                    </BaseButton>
                </div>
            </div>
        </div>

        <!-- Test Result -->
        <div v-if="testResult" :class="['rounded-lg border p-4', getTestResultClass()]">
            <div class="flex items-center gap-3">
                <div v-html="getTestResultIcon()"></div>
                <div>
                    <p class="font-medium">
                        {{ testResult.ok ? 'Koneksi berhasil' : 'Koneksi gagal' }}
                    </p>
                    <p v-if="testResult.ok" class="text-sm mt-1">
                        Via: <strong>{{ testResult.via }}</strong>
                        <span v-if="testResult.count !== undefined"> · Model tersedia: {{ testResult.count }}</span>
                    </p>
                    <p v-else class="text-sm mt-1">{{ testResult.error }}</p>
                </div>
            </div>
            <div v-if="testResult.ok && testResult.models && testResult.models.length > 0" class="mt-3">
                <p class="text-sm font-medium mb-2">Model yang tersedia:</p>
                <div class="flex flex-wrap gap-2">
                    <span
                        v-for="model in testResult.models"
                        :key="model"
                        class="inline-flex items-center px-2.5 py-0.5 rounded-full text-xs font-medium bg-zinc-100 text-zinc-700 dark:bg-zinc-800 dark:text-zinc-300"
                    >
                        {{ model }}
                    </span>
                </div>
            </div>
        </div>

        <!-- Current Config Display (read-only) -->
        <div class="rounded-lg border border-zinc-200 bg-zinc-50 p-4 dark:border-zinc-800 dark:bg-zinc-900/50">
            <h3 class="text-sm font-medium text-zinc-700 dark:text-zinc-300 mb-3">Konfigurasi Saat Ini</h3>
            <dl class="grid grid-cols-1 sm:grid-cols-2 gap-x-4 gap-y-3 text-sm">
                <div>
                    <dt class="text-zinc-500 dark:text-zinc-400">Base URL</dt>
                    <dd class="font-mono text-zinc-900 dark:text-zinc-100">{{ config.base_url || '-' }}</dd>
                </div>
                <div>
                    <dt class="text-zinc-500 dark:text-zinc-400">Model</dt>
                    <dd class="font-mono text-zinc-900 dark:text-zinc-100">{{ config.model || '-' }}</dd>
                </div>
                <div>
                    <dt class="text-zinc-500 dark:text-zinc-400">Status</dt>
                    <dd>
                        <span
                            class="inline-flex items-center px-2 py-0.5 rounded-full text-xs font-medium"
                            :class="
                                config.is_active
                                    ? 'bg-emerald-100 text-emerald-800 dark:bg-emerald-900/30 dark:text-emerald-400'
                                    : 'bg-zinc-100 text-zinc-800 dark:bg-zinc-800 dark:text-zinc-400'
                            "
                        >
                            {{ config.is_active ? 'Aktif' : 'Tidak Aktif' }}
                        </span>
                    </dd>
                </div>
                <div>
                    <dt class="text-zinc-500 dark:text-zinc-400">API Key</dt>
                    <dd class="font-mono text-zinc-900 dark:text-zinc-100">{{ config.masked_api_key }}</dd>
                </div>
            </dl>
        </div>

        <div
            v-if="!isLead"
            class="rounded-lg border border-amber-200 bg-amber-50 p-4 text-amber-800 dark:border-amber-900/30 dark:bg-amber-900/20 dark:text-amber-400"
        >
            <p class="text-sm">
                Hanya Lead yang dapat mengubah pengaturan AI. Anggota hanya dapat melihat konfigurasi saat ini.
            </p>
        </div>
    </div>
</template>
