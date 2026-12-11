<script setup lang="ts">
import { router, usePage } from '@inertiajs/vue3';
import { reactive, computed } from 'vue';

import BaseCheckbox from '@/components/ui/BaseCheckbox.vue';
import BaseTable from '@/components/ui/BaseTable.vue';

interface Product {
    id: number;
    product_code: string;
    name: string;
    category: string | null;
    is_synced: boolean;
    last_synced_at: string | null;
}

defineProps<{
    products: Product[];
}>();

const page = usePage();

const syncing = reactive(new Set<string>());

const isLead = computed(() => page.props.can.roles.includes('lead'));

const dateFormat = new Intl.DateTimeFormat('id-ID', { dateStyle: 'short', timeStyle: 'short' });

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
</script>

<template>
    <div class="flex flex-col gap-6">
        <h1 class="text-2xl font-semibold text-zinc-900 dark:text-zinc-100">Produk</h1>

        <div
            class="overflow-hidden rounded-lg border border-zinc-200 bg-white shadow-sm dark:border-zinc-800 dark:bg-zinc-900"
        >
            <BaseTable>
                <thead
                    class="bg-zinc-50 text-left text-xs font-medium tracking-wider text-zinc-500 uppercase dark:bg-zinc-800"
                >
                    <tr>
                        <th class="w-10 px-4 py-3">#</th>
                        <th class="px-4 py-3">Kode Produk</th>
                        <th class="px-4 py-3">Nama Produk</th>
                        <th class="px-4 py-3">Kategori</th>
                        <th class="w-36 px-4 py-3">Sinkronisasi</th>
                        <th class="w-48 px-4 py-3">Terakhir Sync</th>
                        <th class="w-36 px-4 py-3">Aksi</th>
                    </tr>
                </thead>
                <tbody class="divide-y divide-zinc-200 dark:divide-zinc-800">
                    <tr
                        v-for="(product, index) in products"
                        :key="product.id"
                        class="hover:bg-zinc-50 dark:hover:bg-zinc-800/50"
                    >
                        <td class="px-4 py-3 text-zinc-900 dark:text-zinc-100">{{ index + 1 }}</td>
                        <td class="px-4 py-3 font-mono text-zinc-900 dark:text-zinc-100">{{ product.product_code }}</td>
                        <td class="px-4 py-3 text-zinc-900 dark:text-zinc-100">{{ product.name }}</td>
                        <td class="px-4 py-3 text-zinc-500">{{ product.category ?? '-' }}</td>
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
                Belum ada produk. Produk diambil otomatis saat sinkronisasi pertama kali.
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
