<script setup lang="ts">
// Label, control (default slot), hint and error of one form field.
defineProps<{
    label: string;
    required?: boolean;
    hint?: string;
    /** A message, or the message list the server sends per field. */
    error?: string | string[];
}>();
</script>

<template>
    <label class="ui-label">
        <span>{{ label }} <span v-if="required" class="text-red-500">*</span></span>
        <slot />
        <span v-if="hint" class="text-xs font-normal text-zinc-500 dark:text-zinc-400">{{ hint }}</span>
        <span v-if="error?.length" role="alert" class="font-normal text-red-600 dark:text-red-400">
            {{ Array.isArray(error) ? error[0] : error }}
        </span>
    </label>
</template>
