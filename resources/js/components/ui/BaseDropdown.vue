<script setup lang="ts">
import { Link, router } from '@inertiajs/vue3';
import { onBeforeUnmount, onMounted, ref } from 'vue';

export interface DropdownItem {
    label: string;
    href: string;
}

const props = defineProps<{
    label: string;
    items: DropdownItem[];
    active: boolean;
    isActive: (href: string) => boolean;
    /** Render the items inline (mobile menu) instead of as a popover. */
    expanded?: boolean;
}>();

const open = ref(false);
const root = ref<HTMLElement | null>(null);
const menuId = `menu-${Math.random().toString(36).slice(2, 8)}`;

function onDocumentClick(event: MouseEvent) {
    if (root.value && !root.value.contains(event.target as Node)) {
        open.value = false;
    }
}

function onKeydown(event: KeyboardEvent) {
    if (event.key === 'Escape') {
        open.value = false;
    }
}

let stopNavigate: (() => void) | undefined;

onMounted(() => {
    document.addEventListener('click', onDocumentClick);
    document.addEventListener('keydown', onKeydown);
    stopNavigate = router.on('navigate', () => {
        open.value = false;
    });
});

onBeforeUnmount(() => {
    document.removeEventListener('click', onDocumentClick);
    document.removeEventListener('keydown', onKeydown);
    stopNavigate?.();
});

const linkClass = (href: string) =>
    props.isActive(href)
        ? 'font-medium text-zinc-900 dark:text-zinc-100'
        : 'text-zinc-500 hover:text-zinc-900 dark:text-zinc-400 dark:hover:text-zinc-100';
</script>

<template>
    <div v-if="expanded">
        <p class="px-1 pt-2 text-xs font-medium uppercase tracking-wide text-zinc-400 dark:text-zinc-500">
            {{ label }}
        </p>
        <Link
            v-for="item in items"
            :key="item.href"
            :href="item.href"
            :class="['block py-1.5 pl-3', linkClass(item.href)]"
        >
            {{ item.label }}
        </Link>
    </div>

    <div v-else ref="root" class="relative">
        <button
            type="button"
            :aria-expanded="open"
            aria-haspopup="menu"
            :aria-controls="menuId"
            :class="[
                'flex items-center gap-1',
                active
                    ? 'font-medium text-zinc-900 dark:text-zinc-100'
                    : 'text-zinc-500 hover:text-zinc-900 dark:text-zinc-400 dark:hover:text-zinc-100',
            ]"
            @click="open = !open"
        >
            {{ label }}
            <svg
                class="size-3.5 transition-transform"
                :class="{ 'rotate-180': open }"
                viewBox="0 0 20 20"
                fill="currentColor"
                aria-hidden="true"
            >
                <path
                    fill-rule="evenodd"
                    d="M5.22 7.22a.75.75 0 0 1 1.06 0L10 10.94l3.72-3.72a.75.75 0 1 1 1.06 1.06l-4.25 4.25a.75.75 0 0 1-1.06 0L5.22 8.28a.75.75 0 0 1 0-1.06Z"
                    clip-rule="evenodd"
                />
            </svg>
        </button>

        <div
            v-show="open"
            :id="menuId"
            role="menu"
            class="absolute left-0 z-20 mt-2 min-w-40 rounded border border-zinc-200 bg-white py-1 shadow-lg dark:border-zinc-800 dark:bg-zinc-900"
        >
            <Link
                v-for="item in items"
                :key="item.href"
                :href="item.href"
                v-bind="{ role: 'menuitem' }"
                :class="['block px-3 py-1.5 hover:bg-zinc-50 dark:hover:bg-zinc-800', linkClass(item.href)]"
            >
                {{ item.label }}
            </Link>
        </div>
    </div>
</template>
