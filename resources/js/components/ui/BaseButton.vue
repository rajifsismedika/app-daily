<script setup lang="ts">
defineProps<{
    variant?: 'primary' | 'secondary' | 'danger' | 'ghost';
    type?: 'button' | 'submit' | 'reset';
    disabled?: boolean;
    loading?: boolean;
}>();

const emit = defineEmits<{
    (e: 'click', event: MouseEvent): void;
}>();

const variantClasses = {
    primary: 'bg-indigo-600 text-white hover:bg-indigo-500 focus-visible:outline-indigo-600',
    secondary:
        'bg-zinc-100 text-zinc-900 hover:bg-zinc-200 focus-visible:outline-zinc-600 dark:bg-zinc-800 dark:text-zinc-100 dark:hover:bg-zinc-700',
    danger: 'bg-red-600 text-white hover:bg-red-500 focus-visible:outline-red-600',
    ghost: 'bg-transparent text-zinc-700 hover:bg-zinc-100 focus-visible:outline-zinc-600 dark:text-zinc-300 dark:hover:bg-zinc-800',
};
</script>

<template>
    <button
        :type="type || 'button'"
        :disabled="disabled || loading"
        :class="[
            'inline-flex items-center justify-center rounded-md px-3 py-2 text-sm font-semibold shadow-sm',
            'focus-visible:outline focus-visible:outline-2 focus-visible:outline-offset-2',
            'disabled:pointer-events-none disabled:opacity-50',
            'transition-colors duration-150',
            variantClasses[variant || 'primary'],
        ]"
        @click="$emit('click', $event)"
    >
        <span v-if="loading" class="flex items-center gap-2">
            <svg class="animate-spin h-4 w-4" viewBox="0 0 24 24">
                <circle
                    class="opacity-25"
                    cx="12"
                    cy="12"
                    r="10"
                    stroke="currentColor"
                    stroke-width="3"
                    fill="none"
                ></circle>
                <path
                    class="opacity-75"
                    fill="currentColor"
                    d="M4 12a8 8 0 018-8V0C5.373 0 0 5.373 0 12h4zm2 5.291A7.962 7.962 0 014 12H0c0 3.042 1.135 5.824 3 7.938l3-2.647z"
                ></path>
            </svg>
            <slot name="loading">Memproses…</slot>
        </span>
        <slot v-else></slot>
    </button>
</template>
