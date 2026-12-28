<script setup lang="ts">
// Text input shown as DD/MM/YYYY (a native date input follows the browser locale, e.g. MM/DD/YYYY).
// The model stays ISO (YYYY-MM-DD), which is what the server parses.
import { ref, watch } from 'vue';

defineOptions({ inheritAttrs: false });

const props = defineProps<{ modelValue: string; id?: string }>();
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
const picker = ref<HTMLInputElement | null>(null);

function openPicker() {
    picker.value?.showPicker();
}

function onPick(event: Event) {
    const iso = (event.target as HTMLInputElement).value;
    text.value = toDisplay(iso);
    emit('update:modelValue', iso);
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
    <div class="relative">
        <input
            v-bind="$attrs"
            :id="id"
            type="text"
            inputmode="numeric"
            placeholder="dd/mm/yyyy"
            maxlength="10"
            autocomplete="off"
            class="pr-10"
            :value="text"
            @input="onInput"
        />
        <button
            type="button"
            tabindex="-1"
            aria-label="Pilih tanggal dari kalender"
            class="absolute inset-y-0 right-0 flex w-10 items-center justify-center text-zinc-500 hover:text-zinc-800 dark:hover:text-zinc-200"
            @click="openPicker"
        >
            <svg viewBox="0 0 24 24" class="h-4 w-4" fill="none" stroke="currentColor" stroke-width="2">
                <rect x="3" y="4" width="18" height="18" rx="2" />
                <path d="M16 2v4M8 2v4M3 10h18" />
            </svg>
        </button>
        <input
            ref="picker"
            type="date"
            tabindex="-1"
            aria-hidden="true"
            class="pointer-events-none absolute inset-0 h-full w-full opacity-0"
            :value="modelValue"
            @change="onPick"
        />
    </div>
</template>
