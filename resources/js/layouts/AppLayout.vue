<script setup lang="ts">
import { Link, usePage } from '@inertiajs/vue3';
import { computed } from 'vue';

const page = usePage();

const auth = computed(() => page.props.auth);

const isLead = computed(() => page.props.can.roles.includes('lead'));

const navigation = computed(() =>
    [
        { label: 'Beranda', href: '/' },
        { label: 'Task', href: '/tasks' },
        { label: 'Plan', href: '/plans' },
        { label: 'Worklog', href: '/worklogs' },
        { label: 'Support', href: '/supports' },
        { label: 'Produk', href: '/products', leadOnly: true },
        { label: 'Karyawan', href: '/employees', leadOnly: true },
        { label: 'AI Settings', href: '/ai/settings', leadOnly: true },
        { label: 'AI Task', href: '/ai/tasks', leadOnly: true },
    ].filter((item) => !item.leadOnly || isLead.value),
);

function isActive(href: string): boolean {
    return href === '/' ? page.url === '/' : page.url.startsWith(href);
}
</script>

<template>
    <div class="min-h-screen bg-zinc-50 dark:bg-zinc-950">
        <div v-if="page.props.limitedMode" class="bg-amber-100 px-4 py-2 text-center text-sm text-amber-900">
            TaskMgr tidak bisa dihubungi. Anda masuk dengan kredensial tersimpan — data task dan pengiriman worklog akan
            menyusul saat layanan pulih.
        </div>

        <header
            class="flex items-center justify-between gap-6 border-b border-zinc-200 bg-white px-6 py-3 dark:border-zinc-800 dark:bg-zinc-900"
        >
            <div class="flex items-center gap-6">
                <Link href="/" class="text-base font-semibold text-zinc-900 dark:text-zinc-100">KPI Tim Developer</Link>

                <nav class="flex gap-4 text-sm">
                    <Link
                        v-for="item in navigation"
                        :key="item.href"
                        :href="item.href"
                        :class="
                            isActive(item.href)
                                ? 'font-medium text-zinc-900 dark:text-zinc-100'
                                : 'text-zinc-500 hover:text-zinc-900 dark:text-zinc-400 dark:hover:text-zinc-100'
                        "
                    >
                        {{ item.label }}
                    </Link>
                </nav>
            </div>

            <div class="flex items-center gap-4">
                <p v-if="auth" class="text-xs text-zinc-500 dark:text-zinc-400">{{ auth.name }} · {{ auth.level }}</p>

                <Link
                    href="/logout"
                    method="post"
                    as="button"
                    class="rounded border border-zinc-300 px-3 py-1.5 text-sm text-zinc-700 dark:border-zinc-700 dark:text-zinc-300"
                >
                    Keluar
                </Link>
            </div>
        </header>

        <main class="mx-auto max-w-6xl px-6 py-8">
            <div
                v-if="page.props.error"
                class="mb-4 rounded border border-red-200 bg-red-50 px-3 py-2 text-sm text-red-700 dark:border-red-900 dark:bg-red-950 dark:text-red-300"
            >
                {{ page.props.error }}
            </div>
            <div
                v-if="page.props.success"
                class="mb-4 rounded border border-emerald-200 bg-emerald-50 px-3 py-2 text-sm text-emerald-700 dark:border-emerald-900 dark:bg-emerald-950 dark:text-emerald-300"
            >
                {{ page.props.success }}
            </div>
            <div
                v-if="page.props.status"
                class="mb-4 rounded border border-blue-200 bg-blue-50 px-3 py-2 text-sm text-blue-700 dark:border-blue-900 dark:bg-blue-950 dark:text-blue-300"
            >
                {{ page.props.status }}
            </div>

            <slot />
        </main>
    </div>
</template>
