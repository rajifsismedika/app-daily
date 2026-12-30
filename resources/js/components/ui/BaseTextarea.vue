<script setup lang="ts">
import { fieldClass } from '@/components/ui/field';

const model = defineModel<string>({ required: true });
</script>

<template>
    <textarea v-model="model" rows="4" :class="fieldClass({})" />
</template>
