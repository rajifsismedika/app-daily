<script setup lang="ts">
import { ref } from 'vue';

interface Option {
    value: string;
    label: string;
}

defineProps<{
    modelValue: string[];
    options: Option[];
    placeholder?: string;
    disabled?: boolean;
    multiple?: boolean;
}>();

const emit = defineEmits<{
    (e: 'update:modelValue', value: string[]): void;
}>();

const selectRef = ref<HTMLSelectElement | null>(null);

function handleChange(event: Event) {
    const select = event.target as HTMLSelectElement;
    const selectedOptions = Array.from(select.selectedOptions).map((opt) => opt.value);
    emit('update:modelValue', selectedOptions);
}
</script>

<template>
    <select
        ref="selectRef"
        :value="modelValue"
        :disabled="disabled"
        :multiple="multiple"
        @change="handleChange"
        class="w-full rounded-md border border-zinc-300 bg-white px-3 py-2 text-sm text-zinc-900 placeholder:text-zinc-400 focus:outline-none focus:ring-2 focus:ring-indigo-500 focus:border-indigo-500 dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-100 dark:placeholder:text-zinc-500 disabled:cursor-not-allowed disabled:opacity-50"
    >
        <option v-if="placeholder" value="" disabled>{{ placeholder }}</option>
        <option v-for="option in options" :key="option.value" :value="option.value">
            {{ option.label }}
        </option>
    </select>
</template>
