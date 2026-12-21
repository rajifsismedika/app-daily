<script setup lang="ts">
import { computed } from 'vue';

interface CheckItem {
    key: string;
    label: string;
    detail: string;
    ok: boolean;
}

interface GuideSection {
    title: string;
    steps: string[];
}

const props = defineProps<{
    items: CheckItem[];
    guide: GuideSection[];
}>();

const readyCount = computed(() => props.items.filter((item) => item.ok).length);
const allReady = computed(() => props.items.length > 0 && readyCount.value === props.items.length);
</script>

<template>
    <div class="flex flex-col gap-6">
        <div class="flex flex-wrap items-center justify-between gap-3">
            <div>
                <h1 class="text-2xl font-semibold text-zinc-900 dark:text-zinc-100">Cutover Day-1</h1>
                <p class="text-sm text-zinc-500 dark:text-zinc-400">
                    Kesiapan pemakaian penuh: daftar periksa dari data lokal dan panduan satu halaman.
                </p>
            </div>
            <span
                class="rounded px-2 py-0.5 text-xs font-medium"
                :class="
                    allReady
                        ? 'bg-emerald-100 text-emerald-800 dark:bg-emerald-900 dark:text-emerald-200'
                        : 'bg-amber-100 text-amber-800 dark:bg-amber-900 dark:text-amber-200'
                "
            >
                {{ readyCount }}/{{ items.length }} siap
            </span>
        </div>

        <div class="overflow-x-auto rounded border border-zinc-200 dark:border-zinc-800">
            <table class="w-full text-sm">
                <thead class="bg-zinc-50 text-zinc-600 dark:bg-zinc-900 dark:text-zinc-400">
                    <tr>
                        <th class="px-2 py-1 text-left font-medium">Item</th>
                        <th class="px-2 py-1 text-left font-medium">Detail</th>
                        <th class="px-2 py-1 text-left font-medium">Status</th>
                    </tr>
                </thead>
                <tbody class="divide-y divide-zinc-100 dark:divide-zinc-800">
                    <tr v-for="item in items" :key="item.key">
                        <td class="px-2 py-1 whitespace-nowrap">{{ item.label }}</td>
                        <td class="px-2 py-1 text-zinc-500 dark:text-zinc-400">{{ item.detail }}</td>
                        <td class="px-2 py-1">
                            <span
                                class="rounded px-1.5 py-0.5 text-xs font-medium"
                                :class="
                                    item.ok
                                        ? 'bg-emerald-100 text-emerald-800 dark:bg-emerald-900 dark:text-emerald-200'
                                        : 'bg-amber-100 text-amber-800 dark:bg-amber-900 dark:text-amber-200'
                                "
                            >
                                {{ item.ok ? 'OK' : 'BELUM' }}
                            </span>
                        </td>
                    </tr>
                </tbody>
            </table>
        </div>

        <section class="grid gap-3 sm:grid-cols-2">
            <article
                v-for="(section, index) in guide"
                :key="section.title"
                class="rounded border border-zinc-200 bg-white p-3 dark:border-zinc-800 dark:bg-zinc-900"
            >
                <h2 class="text-sm font-semibold text-zinc-900 dark:text-zinc-100">
                    {{ index + 1 }}. {{ section.title }}
                </h2>
                <ol class="mt-2 list-decimal space-y-1 pl-5 text-sm text-zinc-600 dark:text-zinc-400">
                    <li v-for="step in section.steps" :key="step">{{ step }}</li>
                </ol>
            </article>
        </section>
    </div>
</template>
