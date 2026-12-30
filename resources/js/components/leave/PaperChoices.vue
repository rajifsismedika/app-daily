<script setup lang="ts">
// The form's tick boxes. Only one per question may be ticked, so underneath they are radio inputs.
defineProps<{ field: string; options: { code: string; label: string }[]; invalid?: boolean }>();
const model = defineModel<string>({ required: true });
</script>

<template>
    <div class="grid gap-x-3">
        <label
            v-for="(option, i) in options"
            :key="option.code"
            class="group flex min-h-11 cursor-pointer items-center gap-2 text-sm select-none sm:min-h-8"
            :class="model === option.code ? 'font-medium text-neutral-900' : 'text-neutral-700'"
        >
            <input
                :id="i === 0 ? `f-${field}` : undefined"
                v-model="model"
                type="radio"
                class="peer sr-only"
                :name="field"
                :value="option.code"
                :aria-describedby="invalid ? `e-${field}` : undefined"
            />
            <span
                class="flex h-[1.125rem] w-[1.125rem] shrink-0 items-center justify-center rounded-[5px] border bg-white transition-colors duration-150 group-hover:border-neutral-900 peer-focus-visible:ring-2 peer-focus-visible:ring-neutral-900 peer-focus-visible:ring-offset-2"
                :class="[
                    invalid ? 'border-red-600' : model === option.code ? 'border-neutral-900' : 'border-neutral-400',
                    model === option.code ? 'text-neutral-900' : 'text-transparent',
                ]"
                aria-hidden="true"
            >
                <svg viewBox="0 0 20 20" class="h-4 w-4" fill="none" stroke="currentColor" stroke-width="3">
                    <path d="M4 10.5l4 4 8-9" stroke-linecap="round" stroke-linejoin="round" />
                </svg>
            </span>
            <span class="leading-tight">{{ option.label }}</span>
        </label>
    </div>
</template>
