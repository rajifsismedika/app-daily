<script setup lang="ts">
// One "label : answer" line of the printed form. The paper stays white in dark mode; neutral is used
// because app.css recolours the zinc text classes there.
defineProps<{ label: string; field?: string; error?: string; hint?: string; group?: boolean }>();
</script>

<template>
    <div
        class="grid min-w-0 items-start gap-x-2 sm:grid-cols-[9.5rem_0.5rem_minmax(0,1fr)]"
        :role="group ? 'radiogroup' : undefined"
        :aria-labelledby="group ? `l-${field}` : undefined"
    >
        <component
            :is="group || !field ? 'span' : 'label'"
            :id="field ? `l-${field}` : undefined"
            :for="group || !field ? undefined : `f-${field}`"
            class="py-1.5 text-sm text-neutral-600"
        >
            {{ label }}
        </component>
        <span class="hidden py-1.5 text-sm text-neutral-400 sm:block" aria-hidden="true">:</span>
        <div class="min-w-0">
            <slot />
            <p v-if="error" :id="`e-${field}`" class="mt-1 text-xs font-medium text-red-700">{{ error }}</p>
            <p v-else-if="hint" class="mt-1 text-xs text-neutral-500">{{ hint }}</p>
        </div>
    </div>
</template>
