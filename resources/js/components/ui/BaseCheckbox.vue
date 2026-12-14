<script setup lang="ts">
defineProps<{
    label?: string;
    disabled?: boolean;
    indeterminate?: boolean;
}>();

const checked = defineModel<boolean>({ required: true });
</script>

<template>
    <label class="flex cursor-pointer items-center gap-2 text-sm text-zinc-700 dark:text-zinc-300">
        <input
            v-model="checked"
            type="checkbox"
            :disabled="disabled"
            :indeterminate="indeterminate"
            class="h-4 w-4 rounded border-zinc-300 text-indigo-600 focus:ring-indigo-500 disabled:cursor-not-allowed disabled:opacity-50"
        />
        <span v-if="label">{{ label }}</span>
        <slot />
    </label>
</template>
