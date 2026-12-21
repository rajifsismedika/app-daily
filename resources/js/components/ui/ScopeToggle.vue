<script setup lang="ts">
import { Link, router } from '@inertiajs/vue3';

const props = defineProps<{
    scope: string;
    teamSize: number;
}>();

function choose(next: 'team' | 'all') {
    if (next === props.scope) return;

    const query = Object.fromEntries(new URLSearchParams(window.location.search));
    delete query.scope;
    delete query.page;

    router.get(
        window.location.pathname,
        { ...query, scope: next === 'all' ? 'all' : undefined },
        { preserveState: true, preserveScroll: true, replace: true },
    );
}

const base = 'px-3 py-1 text-sm font-medium transition-colors focus-visible:outline-2 focus-visible:outline-indigo-600';
const on = 'bg-indigo-600 text-white';
const off = 'bg-white text-zinc-700 hover:bg-zinc-100 dark:bg-zinc-900 dark:text-zinc-300 dark:hover:bg-zinc-800';
</script>

<template>
    <div class="flex flex-col gap-1">
        <div
            role="group"
            aria-label="Cakupan data"
            class="inline-flex w-fit overflow-hidden rounded-md border border-zinc-300 dark:border-zinc-700"
        >
            <button
                type="button"
                :aria-pressed="scope !== 'all'"
                :class="[base, scope !== 'all' ? on : off]"
                @click="choose('team')"
            >
                Tim saya ({{ teamSize }})
            </button>
            <button
                type="button"
                :aria-pressed="scope === 'all'"
                :class="[base, 'border-l border-zinc-300 dark:border-zinc-700', scope === 'all' ? on : off]"
                @click="choose('all')"
            >
                Semua staff
            </button>
        </div>
        <p v-if="teamSize === 0 && scope !== 'all'" class="text-xs text-zinc-500 dark:text-zinc-400">
            Belum ada yang dipantau —
            <Link href="/employees" class="text-indigo-600 hover:underline dark:text-indigo-400">atur di Karyawan</Link>
        </p>
    </div>
</template>
