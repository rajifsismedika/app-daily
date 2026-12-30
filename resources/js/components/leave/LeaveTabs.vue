<script setup lang="ts">
import { Link } from '@inertiajs/vue3';

defineProps<{ active: 'list' | 'calendar'; scope: string }>();

const tabs = [
    { key: 'list', label: 'Pengajuan', href: '/leave' },
    { key: 'calendar', label: 'Kalender', href: '/leave/calendar' },
];
</script>

<template>
    <nav aria-label="Menu cuti" class="inline-flex w-fit rounded-full bg-zinc-200/70 p-1 dark:bg-zinc-800">
        <Link
            v-for="tab in tabs"
            :key="tab.key"
            :href="scope === 'all' ? `${tab.href}?scope=all` : tab.href"
            :aria-current="active === tab.key ? 'page' : undefined"
            class="rounded-full px-4 py-1.5 text-sm font-medium transition-colors duration-150 focus-visible:ring-2 focus-visible:ring-indigo-600 focus-visible:outline-none"
            :class="
                active === tab.key
                    ? 'bg-white text-zinc-900 shadow-sm dark:bg-zinc-950 dark:text-zinc-100'
                    : 'text-zinc-600 hover:text-zinc-900 dark:text-zinc-400 dark:hover:text-zinc-100'
            "
        >
            {{ tab.label }}
        </Link>
    </nav>
</template>
