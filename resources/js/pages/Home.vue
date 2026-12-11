<script setup lang="ts">
import { Link } from '@inertiajs/vue3';

interface AppModule {
    name: string;
    description: string;
    href: string | null;
}

const modules: AppModule[] = [
    { name: 'Produk', href: '/products', description: 'Kelola produk & sinkronisasi task' },
    { name: 'Plan', href: null, description: 'Rencana mingguan POA' },
    { name: 'Worklog', href: null, description: 'Catatan harian kerja' },
    { name: 'Catatan', href: null, description: 'Catatan bebas per task' },
    { name: 'Support', href: null, description: 'Tiket support cepat' },
    { name: 'Laporan', href: null, description: 'Ekspor & rekap KPI' },
    { name: 'Karyawan', href: null, description: 'Daftar tim & peran' },
    { name: 'Periode', href: null, description: 'Manajemen periode penilaian' },
];
</script>

<template>
    <p class="mb-4 text-sm text-zinc-600 dark:text-zinc-400">
        Modul yang sudah dibangun: <strong>Produk</strong> (slice S2). Sisanya kerangka S0 — masing-masing diisi pada
        slice berikutnya.
    </p>

    <ul class="grid gap-3 sm:grid-cols-2">
        <li
            v-for="module in modules"
            :key="module.name"
            class="rounded border border-dashed border-zinc-300 bg-white dark:border-zinc-800 dark:bg-zinc-900"
        >
            <Link
                v-if="module.href"
                :href="module.href"
                class="block px-4 py-3 hover:text-indigo-600 dark:hover:text-indigo-400"
            >
                <p class="font-medium text-zinc-900 dark:text-zinc-100">{{ module.name }}</p>
                <p class="text-xs text-zinc-500 dark:text-zinc-400">{{ module.description }}</p>
            </Link>
            <div v-else class="px-4 py-3 opacity-60">
                <p class="font-medium text-zinc-900 dark:text-zinc-100">{{ module.name }}</p>
                <p class="text-xs text-zinc-500 dark:text-zinc-400">{{ module.description }}</p>
            </div>
        </li>
    </ul>
</template>
