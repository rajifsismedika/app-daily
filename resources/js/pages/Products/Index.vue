<script setup lang="ts">
import { router, usePage } from '@inertiajs/vue3';
import { reactive, computed, ref } from 'vue';

import BaseCheckbox from '@/components/ui/BaseCheckbox.vue';
import BaseTable from '@/components/ui/BaseTable.vue';

interface Product {
    id: number;
    product_code: string;
    name: string;
    category: string | null;
    is_synced: boolean;
    last_synced_at: string | null;
    modules_count?: number;
}

interface SyncRun {
    id: number;
    product_code: string | null;
    scope: string;
    status: string;
    fetched_count: number;
    upserted_count: number;
    error_message: string | null;
    started_at: string;
    finished_at: string | null;
    created_at: string;
    updated_at: string;
}

const props = defineProps<{
    products: Product[];
    last_catalog_sync: SyncRun | null;
}>();

const page = usePage();

const syncing = reactive(new Set<string>());
const pullingCatalog = ref(false);
const pullingModules = ref(false);
const batchSyncing = ref(false);

// Persist selection in localStorage across reloads
const STORAGE_KEY = 'products_batch_sync_selection';
const savedSelection = localStorage.getItem(STORAGE_KEY);
const selectedProducts = reactive(new Set<string>(savedSelection ? JSON.parse(savedSelection) : []));

function saveSelection() {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(Array.from(selectedProducts)));
}

const isLead = computed(() => page.props.can.roles.includes('lead'));

const dateFormat = new Intl.DateTimeFormat('id-ID', { dateStyle: 'short', timeStyle: 'short' });

const hasSelection = computed(() => selectedProducts.size > 0);

// Sorted products: selected/checked first, then unchecked (preserving original order within each group)
const sortedProducts = computed(() => {
    return [...props.products].sort((a, b) => {
        const aSelected = selectedProducts.has(a.product_code);
        const bSelected = selectedProducts.has(b.product_code);
        if (aSelected && !bSelected) return -1;
        if (!aSelected && bSelected) return 1;
        return 0;
    });
});

function formatDate(value: string | null): string {
    return value ? dateFormat.format(new Date(value)) : '-';
}

function sync(productCode: string) {
    router.post(
        '/products/sync',
        { product_code: productCode },
        {
            preserveScroll: true,
            onStart: () => syncing.add(productCode),
            onFinish: () => syncing.delete(productCode),
        },
    );
}

function toggleSync(productCode: string, isSynced: boolean) {
    router.post('/products/toggle-sync', { product_code: productCode, is_synced: isSynced }, { preserveScroll: true });
}

function toggleSelect(productCode: string, checked: boolean) {
    if (checked) {
        selectedProducts.add(productCode);
    } else {
        selectedProducts.delete(productCode);
    }
    saveSelection();
}

function toggleSelectAll(checked: boolean) {
    if (checked) {
        props.products.forEach((product) => selectedProducts.add(product.product_code));
    } else {
        selectedProducts.clear();
    }
    saveSelection();
}

async function batchSync() {
    if (selectedProducts.size === 0 || !isLead.value) return;
    batchSyncing.value = true;
    try {
        await router.post(
            '/products/batch-sync',
            { product_codes: Array.from(selectedProducts) },
            {
                preserveScroll: true,
            },
        );
    } finally {
        batchSyncing.value = false;
    }
}

async function pullMaster() {
    if (!isLead.value) return;
    pullingCatalog.value = true;
    try {
        await router.post(
            '/products/pull',
            {},
            {
                preserveScroll: true,
                onSuccess: () => {
                    router.reload();
                },
            },
        );
    } finally {
        pullingCatalog.value = false;
    }
}

function pullModules() {
    if (!isLead.value) return;
    router.post(
        '/products/pull-modules',
        {},
        {
            preserveScroll: true,
            onStart: () => {
                pullingModules.value = true;
            },
            onFinish: () => {
                pullingModules.value = false;
            },
        },
    );
}

function getStatusBadgeClass(status: string): string {
    switch (status) {
        case 'success':
            return 'bg-emerald-100 text-emerald-800 dark:bg-emerald-900/30 dark:text-emerald-400';
        case 'failed':
            return 'bg-red-100 text-red-800 dark:bg-red-900/30 dark:text-red-400';
        case 'running':
            return 'bg-amber-100 text-amber-800 dark:bg-amber-900/30 dark:text-amber-400';
        default:
            return 'bg-zinc-100 text-zinc-800 dark:bg-zinc-800 dark:text-zinc-400';
    }
}
</script>

<template>
    <div class="flex flex-col gap-6">
        <div class="flex flex-col sm:flex-row sm:items-center sm:justify-between gap-4">
            <h1 class="text-2xl font-semibold text-zinc-900 dark:text-zinc-100">Produk</h1>
            <div v-if="isLead" class="flex gap-2">
                <button
                    type="button"
                    :disabled="pullingCatalog"
                    @click="pullMaster"
                    class="inline-flex items-center justify-center rounded-md bg-indigo-600 px-3 py-2 text-sm font-semibold text-white shadow-sm hover:bg-indigo-500 focus-visible:outline focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-indigo-600 disabled:pointer-events-none disabled:opacity-50"
                >
                    {{ pullingCatalog ? 'Mengambil…' : 'Tarik produk + modul dari TaskMgr' }}
                </button>
                <button
                    type="button"
                    :disabled="pullingModules"
                    title="Menarik semua modul (semua produk) dari master TaskMgr"
                    @click="pullModules"
                    class="inline-flex items-center justify-center rounded-md bg-sky-600 px-3 py-2 text-sm font-semibold text-white shadow-sm hover:bg-sky-500 focus-visible:outline focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-sky-600 disabled:pointer-events-none disabled:opacity-50"
                >
                    {{ pullingModules ? 'Mengambil modul…' : 'Tarik modul dari TaskMgr' }}
                </button>
                <button
                    type="button"
                    :disabled="batchSyncing || !hasSelection"
                    @click="batchSync"
                    class="inline-flex items-center justify-center rounded-md bg-amber-600 px-3 py-2 text-sm font-semibold text-white shadow-sm hover:bg-amber-500 focus-visible:outline focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-amber-600 disabled:pointer-events-none disabled:opacity-50"
                >
                    {{
                        batchSyncing
                            ? `Menyinkronkan ${selectedProducts.size} produk…`
                            : `Sinkronkan ulang (${selectedProducts.size})`
                    }}
                </button>
            </div>
        </div>

        <!-- Last Catalog Sync Banner -->
        <div v-if="last_catalog_sync" class="rounded-lg border p-4 bg-zinc-50 dark:bg-zinc-900/50">
            <div class="flex flex-col sm:flex-row sm:items-center sm:justify-between gap-3">
                <div class="flex items-center gap-3">
                    <span
                        class="inline-flex items-center px-2.5 py-0.5 rounded-full text-xs font-medium"
                        :class="getStatusBadgeClass(last_catalog_sync.status)"
                    >
                        {{ last_catalog_sync.status }}
                    </span>
                    <span class="text-sm text-zinc-600 dark:text-zinc-400">
                        Sinkronisasi katalog terakhir:
                        <span class="font-mono ml-1">{{ formatDate(last_catalog_sync.finished_at) }}</span>
                    </span>
                </div>
                <div class="flex flex-wrap items-center gap-4 text-sm text-zinc-600 dark:text-zinc-400">
                    <span>Diambil: <strong>{{ last_catalog_sync.fetched_count }}</strong></span>
                    <span>Disimpan: <strong>{{ last_catalog_sync.upserted_count }}</strong></span>
                    <span v-if="last_catalog_sync.error_message" class="text-red-600 dark:text-red-400">
                        Error: {{ last_catalog_sync.error_message }}
                    </span>
                </div>
            </div>
        </div>

        <div
            class="overflow-hidden rounded-lg border border-zinc-200 bg-white shadow-sm dark:border-zinc-800 dark:bg-zinc-900"
        >
            <BaseTable>
                <thead
                    class="bg-zinc-50 text-left text-xs font-medium tracking-wider text-zinc-500 uppercase dark:bg-zinc-800"
                >
                    <tr>
                        <th class="w-10 px-4 py-3">
                            <BaseCheckbox
                                :model-value="products.length > 0 && selectedProducts.size === products.length"
                                :indeterminate="selectedProducts.size > 0 && selectedProducts.size < products.length"
                                @update:model-value="toggleSelectAll"
                                :disabled="!isLead"
                            />
                        </th>
                        <th class="px-4 py-3">Kode Produk</th>
                        <th class="px-4 py-3">Nama Produk</th>
                        <th class="px-4 py-3">Kategori</th>
                        <th class="w-24 px-4 py-3">Modul</th>
                        <th class="w-36 px-4 py-3">Sinkronisasi</th>
                        <th class="w-48 px-4 py-3">Terakhir Sync</th>
                        <th class="w-36 px-4 py-3">Aksi</th>
                    </tr>
                </thead>
                <tbody class="divide-y divide-zinc-200 dark:divide-zinc-800">
                    <tr
                        v-for="(product, index) in sortedProducts"
                        :key="product.id"
                        class="hover:bg-zinc-50 dark:hover:bg-zinc-800/50"
                    >
                        <td class="px-4 py-3">
                            <BaseCheckbox
                                v-if="isLead"
                                :model-value="selectedProducts.has(product.product_code)"
                                @update:model-value="(checked) => toggleSelect(product.product_code, checked)"
                                :disabled="syncing.has(product.product_code)"
                            />
                            <span v-else class="text-zinc-400 text-sm">#</span>
                        </td>
                        <td class="px-4 py-3 font-mono text-zinc-900 dark:text-zinc-100">{{ product.product_code }}</td>
                        <td class="px-4 py-3 text-zinc-900 dark:text-zinc-100">{{ product.name }}</td>
                        <td class="px-4 py-3 text-zinc-500">{{ product.category ?? '-' }}</td>
                        <td class="px-4 py-3 text-center text-zinc-500">{{ product.modules_count ?? 0 }}</td>
                        <td class="px-4 py-3">
                            <div v-if="isLead">
                                <BaseCheckbox
                                    :model-value="product.is_synced"
                                    :disabled="syncing.has(product.product_code)"
                                    label="Aktif"
                                    @update:model-value="toggleSync(product.product_code, $event)"
                                />
                            </div>
                            <div v-else class="text-zinc-400 text-sm">Hanya Lead</div>
                        </td>
                        <td class="px-4 py-3 text-zinc-500">{{ formatDate(product.last_synced_at) }}</td>
                        <td class="px-4 py-3">
                            <div v-if="isLead">
                                <button
                                    type="button"
                                    :disabled="syncing.has(product.product_code) || !product.is_synced"
                                    class="font-medium text-indigo-600 hover:text-indigo-900 disabled:cursor-not-allowed disabled:text-zinc-300"
                                    @click="sync(product.product_code)"
                                >
                                    {{ syncing.has(product.product_code) ? 'Menyinkronkan…' : 'Sinkronkan sekarang' }}
                                </button>
                            </div>
                            <div v-else class="text-zinc-400 text-sm">Hanya Lead</div>
                        </td>
                    </tr>
                </tbody>
            </BaseTable>

            <p v-if="products.length === 0" class="px-4 py-8 text-center text-zinc-500">
                Belum ada produk. Klik <strong>Tarik daftar produk dari TaskMgr</strong> untuk mengisi daftar.
            </p>
        </div>

        <div class="text-sm text-zinc-500">
            <p>
                Centang <strong>Sinkronisasi</strong> untuk mengaktifkan pengambilan task otomatis untuk produk
                tersebut.
            </p>
            <p>
                Tombol <strong>Sinkronkan sekarang</strong> akan menjalankan job background untuk mengambil task dari
                TaskMgr.
            </p>
        </div>
    </div>
</template>
