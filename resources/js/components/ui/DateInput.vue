<script setup lang="ts">
// Text input shown as DD/MM/YYYY (a native date input follows the browser locale, e.g. MM/DD/YYYY).
// The model stays ISO (YYYY-MM-DD), which is what the server parses.
import { ref, watch } from 'vue';

import CalendarPanel from '@/components/ui/CalendarPanel.vue';
import { fieldClass, type FieldLook } from '@/components/ui/field';
import { popoverClass, usePopover } from '@/components/ui/popover';

defineOptions({ inheritAttrs: false });

const props = defineProps<
    FieldLook & {
        modelValue: string;
        id?: string;
        /** ISO date -> name, shown in red. */
        holidays?: Record<string, string>;
    }
>();
const emit = defineEmits<{ (e: 'update:modelValue', value: string): void }>();

function toDisplay(iso: string): string {
    const m = /^(\d{4})-(\d{2})-(\d{2})$/.exec(iso);
    return m ? `${m[3]}/${m[2]}/${m[1]}` : '';
}

function toIso(display: string): string {
    const m = /^(\d{2})\/(\d{2})\/(\d{4})$/.exec(display);
    if (!m) return '';
    const [, d, mo, y] = m;
    const date = new Date(Number(y), Number(mo) - 1, Number(d));
    const real = date.getFullYear() === Number(y) && date.getMonth() === Number(mo) - 1 && date.getDate() === Number(d);
    return real ? `${y}-${mo}-${d}` : '';
}

const text = ref(toDisplay(props.modelValue));
const field = ref<HTMLInputElement | null>(null);
const calendar = ref<InstanceType<typeof CalendarPanel> | null>(null);
const { anchor, panel, open, show, hide, toggle, onPress, onBeforeToggle } = usePopover();

function onToggle(event: Event) {
    if ((event as ToggleEvent).newState === 'open') calendar.value?.reset();
    onBeforeToggle(event);
}

/** Typing stays possible while the calendar is open. Not on touch, where the keyboard would cover it. */
function onFieldClick() {
    if (window.matchMedia('(pointer: fine)').matches) show();
}

function openByKey() {
    show();
    void calendar.value?.focusDay();
}

function onPick(iso: string) {
    text.value = toDisplay(iso);
    emit('update:modelValue', iso);
    hide();
    field.value?.focus();
}

watch(
    () => props.modelValue,
    (iso) => {
        if (iso !== toIso(text.value)) text.value = toDisplay(iso);
    },
);

function onInput(event: Event) {
    const digits = (event.target as HTMLInputElement).value.replace(/\D/g, '').slice(0, 8);
    const parts = [digits.slice(0, 2), digits.slice(2, 4), digits.slice(4)].filter(Boolean);
    text.value = parts.join('/');
    (event.target as HTMLInputElement).value = text.value;
    emit('update:modelValue', toIso(text.value));
}
</script>

<template>
    <div ref="anchor" class="relative">
        <input
            v-bind="$attrs"
            :id="id"
            ref="field"
            type="text"
            inputmode="numeric"
            placeholder="dd/mm/yyyy"
            maxlength="10"
            autocomplete="off"
            class="pr-10"
            :class="fieldClass(props)"
            :value="text"
            @input="onInput"
            @click="onFieldClick"
            @keydown.down.prevent="openByKey"
            @keydown.tab="hide"
        />
        <button
            type="button"
            tabindex="-1"
            aria-label="Pilih tanggal dari kalender"
            :aria-expanded="open"
            class="absolute inset-y-0 right-0 flex w-10 items-center justify-center text-neutral-500 transition-colors hover:text-neutral-800"
            @pointerdown="onPress"
            @click="toggle"
        >
            <svg viewBox="0 0 24 24" class="h-4 w-4" fill="none" stroke="currentColor" stroke-width="2">
                <rect x="3" y="4" width="18" height="18" rx="2" />
                <path d="M16 2v4M8 2v4M3 10h18" />
            </svg>
        </button>
        <div
            ref="panel"
            popover="auto"
            role="dialog"
            aria-label="Pilih tanggal"
            :class="popoverClass"
            @beforetoggle="onToggle"
            @keydown.esc.stop
        >
            <CalendarPanel ref="calendar" :model-value="modelValue" :holidays="holidays" @select="onPick" />
        </div>
    </div>
</template>
