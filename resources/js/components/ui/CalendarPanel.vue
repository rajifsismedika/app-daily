<script setup lang="ts">
// Month grid for DateInput. The title steps out to months, then years, so a birth date is a few clicks.
import { computed, nextTick, ref } from 'vue';

const props = defineProps<{ modelValue: string; holidays?: Record<string, string> }>();
const emit = defineEmits<{ (e: 'select', iso: string): void }>();

const WEEKDAYS = ['Sen', 'Sel', 'Rab', 'Kam', 'Jum', 'Sab', 'Min'];
const MONTHS = ['Jan', 'Feb', 'Mar', 'Apr', 'Mei', 'Jun', 'Jul', 'Agu', 'Sep', 'Okt', 'Nov', 'Des'];

function toIso(d: Date): string {
    return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;
}
function fromIso(iso: string): Date {
    const [y, m, d] = iso.split('-').map(Number);
    return new Date(y, m - 1, d);
}

function dayLabel(iso: string): string {
    const date = fromIso(iso).toLocaleDateString('id-ID', { day: 'numeric', month: 'long', year: 'numeric' });
    const holiday = props.holidays?.[iso];
    return holiday ? `${date}, ${holiday}` : date;
}

const root = ref<HTMLElement | null>(null);
const mode = ref<'days' | 'months' | 'years'>('days');
const cursor = ref(new Date());
const today = ref(toIso(new Date()));

const year = computed(() => cursor.value.getFullYear());
const month = computed(() => cursor.value.getMonth());
const firstYear = computed(() => year.value - (year.value % 12));
const title = computed(() => {
    if (mode.value === 'years') return `${firstYear.value} – ${firstYear.value + 11}`;
    if (mode.value === 'months') return String(year.value);
    return cursor.value.toLocaleDateString('id-ID', { month: 'long', year: 'numeric' });
});

/** Always six weeks, so the panel keeps its height. */
const days = computed(() => {
    const offset = (new Date(year.value, month.value, 1).getDay() + 6) % 7;
    return Array.from({ length: 42 }, (_, i) => {
        const date = new Date(year.value, month.value, 1 - offset + i);
        return { iso: toIso(date), number: date.getDate(), outside: date.getMonth() !== month.value };
    });
});
const cursorIso = computed(() => toIso(cursor.value));

/** Same day in another month, held to that month's last day. */
function moveMonths(count: number) {
    const last = new Date(year.value, month.value + count + 1, 0).getDate();
    cursor.value = new Date(year.value, month.value + count, Math.min(cursor.value.getDate(), last));
}

function page(direction: 1 | -1) {
    moveMonths(direction * { days: 1, months: 12, years: 144 }[mode.value]);
}

function pickMonth(index: number) {
    moveMonths(index - month.value);
    mode.value = 'days';
}

function pickYear(value: number) {
    moveMonths((value - year.value) * 12);
    mode.value = 'months';
}

async function focusDay() {
    await nextTick();
    root.value?.querySelector<HTMLElement>(`[data-day="${cursorIso.value}"]`)?.focus({ preventScroll: true });
}

function onDayKey(event: KeyboardEvent) {
    const steps: Record<string, number> = { ArrowLeft: -1, ArrowRight: 1, ArrowUp: -7, ArrowDown: 7 };
    if (event.key in steps) {
        cursor.value = new Date(year.value, month.value, cursor.value.getDate() + steps[event.key]);
    } else if (event.key === 'PageUp') moveMonths(-1);
    else if (event.key === 'PageDown') moveMonths(1);
    else return;
    event.preventDefault();
    void focusDay();
}

/** Called each time the popover opens. */
function reset() {
    today.value = toIso(new Date());
    cursor.value = props.modelValue ? fromIso(props.modelValue) : new Date();
    mode.value = 'days';
}

defineExpose({ reset, focusDay });

const focusRing = 'focus-visible:ring-2 focus-visible:ring-zinc-900 focus:outline-none! dark:focus-visible:ring-white';
const chosen = 'bg-zinc-900 font-semibold text-white';
const plain = 'hover:bg-zinc-100 dark:hover:bg-zinc-800';
const arrow = ['flex h-10 w-10 items-center justify-center rounded-full transition-colors', plain, focusRing];
const tile = 'flex h-14 items-center justify-center rounded-xl text-sm transition-colors';
</script>

<template>
    <div ref="root" class="w-72 p-1 select-none">
        <div class="mb-1 flex items-center justify-between">
            <button type="button" :class="arrow" aria-label="Sebelumnya" @click="page(-1)">
                <svg viewBox="0 0 24 24" class="h-4 w-4" fill="none" stroke="currentColor" stroke-width="2.25">
                    <path d="M15 5l-7 7 7 7" stroke-linecap="round" stroke-linejoin="round" />
                </svg>
            </button>
            <button
                type="button"
                class="h-10 rounded-full px-4 text-sm font-semibold transition-colors"
                :class="[plain, focusRing]"
                :disabled="mode === 'years'"
                aria-live="polite"
                @click="mode = mode === 'days' ? 'months' : 'years'"
            >
                {{ title }}
            </button>
            <button type="button" :class="arrow" aria-label="Berikutnya" @click="page(1)">
                <svg viewBox="0 0 24 24" class="h-4 w-4" fill="none" stroke="currentColor" stroke-width="2.25">
                    <path d="M9 5l7 7-7 7" stroke-linecap="round" stroke-linejoin="round" />
                </svg>
            </button>
        </div>

        <div class="h-[16.5rem]">
            <template v-if="mode === 'days'">
                <div class="grid grid-cols-7 text-center text-xs text-zinc-500" aria-hidden="true">
                    <span v-for="day in WEEKDAYS" :key="day" class="py-1.5">{{ day }}</span>
                </div>
                <div class="grid grid-cols-7 justify-items-center" @keydown="onDayKey">
                    <button
                        v-for="day in days"
                        :key="day.iso"
                        type="button"
                        :data-day="day.iso"
                        :tabindex="day.iso === cursorIso ? 0 : -1"
                        :title="holidays?.[day.iso]"
                        :aria-label="dayLabel(day.iso)"
                        :aria-pressed="day.iso === modelValue"
                        class="flex h-9 w-9 items-center justify-center rounded-full text-sm tabular-nums transition-colors"
                        :class="[
                            focusRing,
                            day.iso === modelValue ? chosen : plain,
                            day.iso !== modelValue && holidays?.[day.iso]
                                ? 'font-semibold text-red-700 dark:text-red-400'
                                : '',
                            day.iso !== modelValue && day.outside ? 'opacity-40' : '',
                            day.iso !== modelValue && day.iso === today ? 'font-semibold ring-1 ring-zinc-400' : '',
                        ]"
                        @click="emit('select', day.iso)"
                    >
                        {{ day.number }}
                    </button>
                </div>
            </template>
            <div v-else-if="mode === 'months'" class="grid grid-cols-3 gap-1 pt-2">
                <button
                    v-for="(name, i) in MONTHS"
                    :key="name"
                    type="button"
                    :class="[tile, focusRing, i === month ? chosen : plain]"
                    @click="pickMonth(i)"
                >
                    {{ name }}
                </button>
            </div>
            <div v-else class="grid grid-cols-3 gap-1 pt-2">
                <button
                    v-for="n in 12"
                    :key="n"
                    type="button"
                    :class="[tile, focusRing, firstYear + n - 1 === year ? chosen : plain]"
                    @click="pickYear(firstYear + n - 1)"
                >
                    {{ firstYear + n - 1 }}
                </button>
            </div>
        </div>

        <div class="mt-1 flex justify-between">
            <button
                type="button"
                class="h-10 rounded-full px-4 text-sm font-medium transition-colors"
                :class="[plain, focusRing]"
                @click="emit('select', '')"
            >
                Kosongkan
            </button>
            <button
                type="button"
                class="h-10 rounded-full px-4 text-sm font-medium transition-colors"
                :class="[plain, focusRing]"
                @click="emit('select', today)"
            >
                Hari ini
            </button>
        </div>
    </div>
</template>
