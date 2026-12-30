<script setup lang="ts">
// Dialog holding a form. Native <dialog>: focus trap and Escape come from the browser.
import { onMounted, ref, useId, watch } from 'vue';

const props = defineProps<{ open: boolean; title: string; size?: 'md' | 'lg' }>();
const emit = defineEmits<{ (e: 'close'): void }>();
const titleId = useId();
const dialog = ref<HTMLDialogElement | null>(null);

function sync() {
    if (props.open) dialog.value?.showModal();
    else dialog.value?.close();
}

onMounted(sync);
watch(() => props.open, sync, { flush: 'post' });
</script>

<template>
    <!-- mousedown, so that dragging a text selection out of the dialog does not close it -->
    <dialog
        ref="dialog"
        :aria-labelledby="titleId"
        class="ui-dialog m-auto max-h-[calc(100dvh-2rem)] overflow-y-auto overscroll-contain text-zinc-900 backdrop:bg-zinc-950/50 dark:text-zinc-100"
        :class="size === 'lg' ? 'w-[min(42rem,calc(100vw-2rem))]' : 'w-[min(28rem,calc(100vw-2rem))]'"
        @mousedown.self="emit('close')"
        @keydown.esc.stop
        @close="emit('close')"
    >
        <template v-if="open">
            <div class="flex items-center justify-between gap-3 px-4 pt-5 sm:px-6">
                <h2 :id="titleId" tabindex="-1" autofocus class="text-lg font-semibold outline-none">{{ title }}</h2>
                <button
                    type="button"
                    aria-label="Tutup"
                    class="-mr-2 flex h-10 w-10 shrink-0 items-center justify-center rounded-full text-zinc-500 transition-colors hover:bg-zinc-100 hover:text-zinc-900 dark:text-zinc-400 dark:hover:bg-zinc-800 dark:hover:text-zinc-100"
                    @click="emit('close')"
                >
                    <svg viewBox="0 0 24 24" class="h-5 w-5" fill="none" stroke="currentColor" stroke-width="2">
                        <path d="M6 18L18 6M6 6l12 12" stroke-linecap="round" />
                    </svg>
                </button>
            </div>
            <div class="p-4 sm:px-6 sm:pb-6"><slot /></div>
        </template>
    </dialog>
</template>
