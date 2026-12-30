<script setup lang="ts">
import { Link } from '@inertiajs/vue3';

defineProps<{ href: string; label?: string }>();
</script>

<template>
    <Link
        :href="href"
        class="group inline-flex h-11 w-fit items-center gap-2.5 rounded-full bg-white pr-5 pl-1.5 text-sm font-medium text-zinc-700 shadow-sm transition-shadow duration-150 hover:shadow-md focus-visible:ring-2 focus-visible:ring-indigo-600 focus-visible:outline-none dark:bg-zinc-800 dark:text-zinc-200"
    >
        <span
            class="flex h-8 w-8 items-center justify-center rounded-full bg-zinc-100 text-zinc-700 transition-colors duration-150 group-hover:bg-indigo-600 group-hover:text-white dark:bg-zinc-700"
            aria-hidden="true"
        >
            <svg
                viewBox="0 0 24 24"
                class="h-4 w-4 transition-transform duration-150 motion-safe:group-hover:-translate-x-0.5"
                fill="none"
                stroke="currentColor"
                stroke-width="2.25"
            >
                <path d="M15 5l-7 7 7 7" stroke-linecap="round" stroke-linejoin="round" />
            </svg>
        </span>
        {{ label ?? 'Kembali' }}
    </Link>
</template>
