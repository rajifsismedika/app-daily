<script setup lang="ts" generic="T extends string | number | null">
// Styled single select. Attributes (id, disabled, aria-*, class) go to the button.
import { computed, nextTick, ref, useId } from 'vue';

import { fieldClass, type FieldLook } from '@/components/ui/field';
import { popoverClass, usePopover } from '@/components/ui/popover';

defineOptions({ inheritAttrs: false });

type Option = { label: string } & ({ value: T } | { code: T });

const props = defineProps<FieldLook & { options: Option[]; placeholder?: string; required?: boolean }>();
const model = defineModel<T>({ required: true });

const { anchor, panel, open, show, hide, toggle, onPress, onBeforeToggle } = usePopover(true);
const listId = useId();
const active = ref(0);
const items = computed(() => props.options.map((o) => ({ value: 'value' in o ? o.value : o.code, label: o.label })));
const label = computed(() => items.value.find((o) => o.value === model.value)?.label);

function focusOption(index: number) {
    active.value = Math.max(0, Math.min(index, items.value.length - 1));
    void nextTick(() =>
        panel.value?.querySelectorAll<HTMLElement>('[role=option]')[active.value]?.focus({ preventScroll: false }),
    );
}

function focusSelected() {
    focusOption(
        Math.max(
            0,
            items.value.findIndex((o) => o.value === model.value),
        ),
    );
}

function onClick() {
    toggle();
    if (open.value) focusSelected();
}

function openByKey() {
    show();
    focusSelected();
}

function choose(value: T) {
    model.value = value;
    hide();
    anchor.value?.focus();
}

function onKey(event: KeyboardEvent) {
    const moves: Record<string, number> = {
        ArrowDown: active.value + 1,
        ArrowUp: active.value - 1,
        Home: 0,
        End: items.value.length - 1,
    };
    if (event.key === 'Escape') {
        // The browser closes the list; the dialog or panel around it must stay.
        event.stopPropagation();
    } else if (event.key in moves) {
        event.preventDefault();
        focusOption(moves[event.key]);
    } else if (event.key === 'Tab') {
        hide();
    } else if (/^\S$/.test(event.key)) {
        const found = items.value.findIndex((o) => o.label.toLowerCase().startsWith(event.key.toLowerCase()));
        if (found >= 0) focusOption(found);
    }
}

defineExpose({ focus: () => anchor.value?.focus() });
</script>

<template>
    <div class="relative">
        <button
            v-bind="$attrs"
            ref="anchor"
            type="button"
            aria-haspopup="listbox"
            :aria-expanded="open"
            :aria-controls="listId"
            :class="fieldClass(props)"
            class="flex items-center justify-between gap-2 text-left"
            @pointerdown="onPress"
            @click="onClick"
            @keydown.down.prevent="openByKey"
            @keydown.up.prevent="openByKey"
        >
            <span class="truncate" :class="label ? '' : 'text-neutral-500'">{{ label ?? placeholder ?? 'Pilih' }}</span>
            <svg
                viewBox="0 0 24 24"
                class="h-4 w-4 shrink-0 text-neutral-500 transition-transform duration-150"
                :class="open ? 'rotate-180' : ''"
                fill="none"
                stroke="currentColor"
                stroke-width="2"
                aria-hidden="true"
            >
                <path d="M6 9l6 6 6-6" stroke-linecap="round" stroke-linejoin="round" />
            </svg>
        </button>
        <!-- Lets the browser's own "please fill out this field" check work. -->
        <input
            v-if="required"
            :value="model ?? ''"
            required
            tabindex="-1"
            aria-hidden="true"
            class="pointer-events-none absolute inset-x-0 bottom-0 h-px opacity-0"
            @focus="anchor?.focus()"
        />
        <div
            :id="listId"
            ref="panel"
            popover="auto"
            role="listbox"
            :class="[popoverClass, 'max-h-72 overflow-y-auto']"
            @beforetoggle="onBeforeToggle"
            @keydown="onKey"
        >
            <button
                v-for="(option, i) in items"
                :key="String(option.value)"
                type="button"
                role="option"
                tabindex="-1"
                :aria-selected="option.value === model"
                class="flex min-h-10 w-full items-center justify-between gap-6 rounded-xl px-3 text-left text-sm whitespace-nowrap hover:bg-zinc-100 focus:bg-zinc-100 focus:outline-none! dark:hover:bg-zinc-800 dark:focus:bg-zinc-800"
                :class="option.value === model ? 'font-medium' : ''"
                @pointermove="active = i"
                @click="choose(option.value)"
            >
                {{ option.label }}
                <svg
                    v-if="option.value === model"
                    viewBox="0 0 20 20"
                    class="h-4 w-4"
                    fill="none"
                    stroke="currentColor"
                    stroke-width="2.5"
                    aria-hidden="true"
                >
                    <path d="M4 10.5l4 4 8-9" stroke-linecap="round" stroke-linejoin="round" />
                </svg>
            </button>
        </div>
    </div>
</template>
