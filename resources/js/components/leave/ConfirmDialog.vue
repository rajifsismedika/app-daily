<script setup lang="ts">
// Native <dialog>: focus trap, Escape and the backdrop come from the browser.
import { ref, useId, watch } from 'vue';

const props = defineProps<{
    open: boolean;
    title: string;
    confirmLabel: string;
    busyLabel: string;
    busy?: boolean;
    danger?: boolean;
}>();
const emit = defineEmits<{ (e: 'confirm'): void; (e: 'close'): void }>();
const titleId = useId();
const dialog = ref<HTMLDialogElement | null>(null);

watch(
    () => props.open,
    (open) => (open ? dialog.value?.showModal() : dialog.value?.close()),
);

function onCancel(event: Event) {
    if (props.busy) event.preventDefault();
}
</script>

<template>
    <dialog
        ref="dialog"
        :aria-labelledby="titleId"
        class="m-auto w-[min(28rem,calc(100vw-2rem))] rounded-3xl bg-white p-6 text-zinc-900 shadow-2xl backdrop:bg-zinc-950/50 dark:bg-zinc-900 dark:text-zinc-100"
        @cancel="onCancel"
        @close="emit('close')"
    >
        <h2 :id="titleId" class="text-lg font-semibold">{{ title }}</h2>
        <div class="mt-2 text-sm leading-relaxed text-zinc-600 dark:text-zinc-300"><slot /></div>
        <div class="mt-6 flex justify-end gap-2">
            <button
                type="button"
                :disabled="busy"
                class="min-h-11 rounded-full px-5 text-sm font-medium text-zinc-700 transition-colors hover:bg-zinc-100 focus-visible:ring-2 focus-visible:ring-indigo-600 focus-visible:outline-none disabled:opacity-50 dark:text-zinc-300 dark:hover:bg-zinc-800"
                @click="emit('close')"
            >
                Batal
            </button>
            <button
                type="button"
                :disabled="busy"
                class="min-h-11 rounded-full px-5 text-sm font-semibold text-white transition-colors focus-visible:ring-2 focus-visible:ring-offset-2 focus-visible:outline-none disabled:opacity-60"
                :class="
                    danger
                        ? 'bg-red-600 hover:bg-red-700 focus-visible:ring-red-600'
                        : 'bg-indigo-600 hover:bg-indigo-700 focus-visible:ring-indigo-600'
                "
                @click="emit('confirm')"
            >
                {{ busy ? busyLabel : confirmLabel }}
            </button>
        </div>
    </dialog>
</template>
