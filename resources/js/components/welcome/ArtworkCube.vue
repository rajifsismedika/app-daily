<script setup lang="ts">
import { computed } from 'vue';

import { cubeFaces } from './lattice';

const props = defineProps<{
    x: number;
    y: number;
    side: number;
    fills: { top: string; front: string; side: string };
    highlight?: string;
}>();

const faces = computed(() => cubeFaces(props.x, props.y, props.side));
</script>

<template>
    <polygon :points="faces.side" :fill="fills.side" />
    <polygon :points="faces.top" :fill="fills.top" />
    <polygon :points="faces.front" :fill="fills.front" />
    <polyline
        v-if="highlight"
        :points="faces.ridge"
        fill="none"
        :stroke="highlight"
        stroke-opacity="0.5"
        stroke-width="0.75"
        stroke-linejoin="round"
        stroke-linecap="round"
    />
</template>
