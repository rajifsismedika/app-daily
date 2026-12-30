<script setup lang="ts">
import { Link, router, usePage } from '@inertiajs/vue3';
import { computed, onBeforeUnmount, onMounted, ref } from 'vue';
import BaseDropdown from '@/components/ui/BaseDropdown.vue';
import { applyTheme, persistTheme, storedTheme } from '@/theme';

interface NavLink {
    label: string;
    href: string;
    /** Permission the viewer must hold; omitted for links every signed-in user sees. */
    permission?: string;
}

interface NavGroup {
    label: string;
    items: NavLink[];
}

const page = usePage();

const auth = computed(() => page.props.auth);

const can = computed(() => page.props.can);

function hasPermission(permission: string): boolean {
    return can.value.permissions.includes(permission);
}

const primaryLinks: NavLink[] = [
    { label: 'Beranda', href: '/' },
    { label: 'Task', href: '/tasks' },
    { label: 'Plan', href: '/plans' },
    { label: 'Worklog', href: '/worklogs' },
    { label: 'Support', href: '/supports' },
    { label: 'Catatan', href: '/notes' },
    { label: 'Cuti', href: '/leave', permission: 'leave.request' },
];

const adminGroups: NavGroup[] = [
    {
        label: 'Penilaian & Periode',
        items: [
            { label: 'Penilaian', href: '/assessments', permission: 'reviews.manage' },
            { label: 'Backfill', href: '/backfill', permission: 'backfill.manage' },
            { label: 'Periode', href: '/periods', permission: 'periods.manage' },
        ],
    },
    {
        label: 'Data',
        items: [
            { label: 'Produk', href: '/products', permission: 'products.manage' },
            { label: 'Karyawan', href: '/employees', permission: 'employees.manage' },
            { label: 'Master Holiday', href: '/holidays', permission: 'leave.manage' },
            { label: 'Peran & Izin', href: '/roles', permission: 'roles.manage' },
            { label: 'Cutover', href: '/cutover', permission: 'periods.manage' },
        ],
    },
    {
        label: 'AI',
        items: [
            { label: 'AI Task', href: '/ai/tasks', permission: 'products.manage' },
            { label: 'AI Settings', href: '/ai/settings', permission: 'products.manage' },
        ],
    },
];

// A group shows when at least one of its links is permitted; the rest of its links are dropped.
const groups = computed<NavGroup[]>(() =>
    adminGroups
        .map((group) => ({
            label: group.label,
            items: group.items.filter((item) => !item.permission || hasPermission(item.permission)),
        }))
        .filter((group) => group.items.length > 0),
);

function isActive(href: string): boolean {
    const path = page.url.split('?')[0];

    return href === '/' ? path === '/' : path === href || path.startsWith(`${href}/`);
}

const groupActive = (group: NavGroup) => group.items.some((item) => isActive(item.href));

const linkClass = (href: string) =>
    isActive(href)
        ? 'font-medium text-zinc-900 dark:text-zinc-100'
        : 'text-zinc-500 hover:text-zinc-900 dark:text-zinc-400 dark:hover:text-zinc-100';

const isDark = ref(false);

onMounted(() => {
    isDark.value = storedTheme() === 'dark';
});

function toggleTheme(): void {
    const next = isDark.value ? 'light' : 'dark';

    isDark.value = next === 'dark';
    applyTheme(next);
    persistTheme(next);
}

const mobileOpen = ref(false);
const stopNavigate = router.on('navigate', () => {
    mobileOpen.value = false;
});
onBeforeUnmount(stopNavigate);
</script>

<template>
    <div class="min-h-screen bg-zinc-50 dark:bg-zinc-950">
        <div v-if="page.props.limitedMode" class="bg-amber-100 px-4 py-2 text-center text-sm text-amber-900">
            TaskMgr tidak bisa dihubungi. Anda masuk dengan kredensial tersimpan — data task dan pengiriman worklog akan
            menyusul saat layanan pulih.
        </div>

        <header class="border-b border-zinc-200 bg-white dark:border-zinc-800 dark:bg-zinc-900">
            <div class="flex items-center justify-between gap-4 px-4 py-3 md:px-6">
                <div class="flex items-center gap-6">
                    <Link href="/" class="text-base font-semibold whitespace-nowrap text-zinc-900 dark:text-zinc-100">
                        KPI Tim Developer
                    </Link>

                    <nav class="hidden items-center gap-4 text-sm md:flex" aria-label="Navigasi utama">
                        <Link
                            v-for="item in primaryLinks"
                            :key="item.href"
                            :href="item.href"
                            :class="linkClass(item.href)"
                        >
                            {{ item.label }}
                        </Link>

                        <BaseDropdown
                            v-for="group in groups"
                            :key="group.label"
                            :label="group.label"
                            :items="group.items"
                            :active="groupActive(group)"
                            :is-active="isActive"
                        />
                    </nav>
                </div>

                <div class="flex items-center gap-3">
                    <p v-if="auth" class="hidden text-xs whitespace-nowrap text-zinc-500 sm:block dark:text-zinc-400">
                        {{ auth.name }} · {{ auth.level }}
                    </p>

                    <button
                        type="button"
                        class="rounded border border-zinc-300 p-1.5 text-zinc-700 dark:border-zinc-700 dark:text-zinc-300"
                        :aria-label="isDark ? 'Ganti ke mode terang' : 'Ganti ke mode gelap'"
                        :aria-pressed="isDark"
                        :title="isDark ? 'Mode gelap aktif' : 'Mode terang aktif'"
                        @click="toggleTheme"
                    >
                        <svg v-if="isDark" class="size-5" viewBox="0 0 20 20" fill="currentColor" aria-hidden="true">
                            <path
                                d="M10 2a1 1 0 0 1 1 1v1a1 1 0 1 1-2 0V3a1 1 0 0 1 1-1Zm4.22 2.78a1 1 0 0 1 1.42 1.42l-.71.71a1 1 0 1 1-1.42-1.42l.71-.71ZM17 9a1 1 0 1 1 0 2h-1a1 1 0 1 1 0-2h1ZM5.22 6.2a1 1 0 0 1 0 1.42l-.71.71A1 1 0 0 1 3.1 6.91l.71-.71a1 1 0 0 1 1.41 0ZM5.22 15.22l.71.71a1 1 0 1 1-1.42 1.42l-.71-.71a1 1 0 1 1 1.42-1.42ZM17 10a7 7 0 1 1-14 0 7 7 0 0 1 14 0Zm-2 0a5 5 0 1 0-10 0 5 5 0 0 0 10 0Z"
                                clip-rule="evenodd"
                                fill-rule="evenodd"
                            />
                        </svg>
                        <svg v-else class="size-5" viewBox="0 0 20 20" fill="currentColor" aria-hidden="true">
                            <path d="M17.293 13.293A8 8 0 0 1 6.707 2.707a8.001 8.001 0 1 0 10.586 10.586Z" />
                        </svg>
                    </button>

                    <Link
                        href="/logout"
                        method="post"
                        as="button"
                        class="rounded border border-zinc-300 px-3 py-1.5 text-sm text-zinc-700 dark:border-zinc-700 dark:text-zinc-300"
                    >
                        Keluar
                    </Link>

                    <button
                        type="button"
                        class="rounded border border-zinc-300 p-1.5 text-zinc-700 md:hidden dark:border-zinc-700 dark:text-zinc-300"
                        :aria-expanded="mobileOpen"
                        aria-controls="mobile-nav"
                        aria-label="Menu"
                        @click="mobileOpen = !mobileOpen"
                    >
                        <svg class="size-5" viewBox="0 0 20 20" fill="currentColor" aria-hidden="true">
                            <path
                                fill-rule="evenodd"
                                d="M2 4.75A.75.75 0 0 1 2.75 4h14.5a.75.75 0 0 1 0 1.5H2.75A.75.75 0 0 1 2 4.75Zm0 5.25a.75.75 0 0 1 .75-.75h14.5a.75.75 0 0 1 0 1.5H2.75A.75.75 0 0 1 2 10Zm0 5.25a.75.75 0 0 1 .75-.75h14.5a.75.75 0 0 1 0 1.5H2.75a.75.75 0 0 1-.75-.75Z"
                                clip-rule="evenodd"
                            />
                        </svg>
                    </button>
                </div>
            </div>

            <nav
                v-show="mobileOpen"
                id="mobile-nav"
                class="border-t border-zinc-200 px-4 py-2 text-sm md:hidden dark:border-zinc-800"
                aria-label="Navigasi seluler"
            >
                <p v-if="auth" class="py-1 text-xs text-zinc-500 sm:hidden dark:text-zinc-400">
                    {{ auth.name }} · {{ auth.level }}
                </p>
                <Link
                    v-for="item in primaryLinks"
                    :key="item.href"
                    :href="item.href"
                    :class="['block py-1.5', linkClass(item.href)]"
                >
                    {{ item.label }}
                </Link>

                <BaseDropdown
                    v-for="group in groups"
                    :key="group.label"
                    :label="group.label"
                    :items="group.items"
                    :active="groupActive(group)"
                    :is-active="isActive"
                    expanded
                />
            </nav>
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
