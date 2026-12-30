<script setup lang="ts" generic="T extends string | number | null">
import { fieldClass, type FieldLook } from '@/components/ui/field';

const props = defineProps<FieldLook & { type?: string }>();
const model = defineModel<T>({ required: true });
</script>

<template>
    <input v-model="model" :type="type || 'text'" :class="fieldClass(props)" />
</template>
