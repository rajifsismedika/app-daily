<script setup lang="ts">
import { Link } from '@inertiajs/vue3';
import { computed, ref } from 'vue';

import LeaveTabs from '@/components/leave/LeaveTabs.vue';
import { formatRange, initials } from '@/components/leave/leave';
import ScopeToggle from '@/components/ui/ScopeToggle.vue';

interface Away {
    id: number;
    employee_id: number;
    name: string;
    replacement_name: string;
    start_date: string;
    end_date: string;
    return_date: string;
    total_days: number;
    approved: boolean;
}

const props = defineProps<{
    month: string;
    today: string;
    leaves: Away[];
    is_lead: boolean;
    scope: string;
    team_size: number;
}>();

const WEEKDAYS = ['Sen', 'Sel', 'Rab', 'Kam', 'Jum', 'Sab', 'Min'];

function toDate(iso: string): Date {
    const [y, m, d] = iso.split('-').map(Number);
    return new Date(y, m - 1, d);
}
function toIso(d: Date): string {
    return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;
}

const first = toDate(props.month);
const title = first.toLocaleDateString('id-ID', { month: 'long', year: 'numeric' });
const scopeQuery = computed(() => (props.scope === 'all' ? '&scope=all' : ''));
const monthHref = (offset: number) =>
    `/leave/calendar?month=${toIso(new Date(first.getFullYear(), first.getMonth() + offset, 1)).slice(0, 7)}${scopeQuery.value}`;
const isThisMonth = props.today.slice(0, 7) === props.month.slice(0, 7);

const search = ref('');
const shown = computed(() => {
    const term = search.value.trim().toLowerCase();
    return term ? props.leaves.filter((l) => l.name.toLowerCase().includes(term)) : props.leaves;
});
const awayOn = (iso: string) => shown.value.filter((l) => l.start_date <= iso && iso <= l.end_date);

const blanks = (first.getDay() + 6) % 7;
const lastDay = new Date(first.getFullYear(), first.getMonth() + 1, 0).getDate();
const days = computed(() =>
    Array.from({ length: lastDay }, (_, i) => {
        const date = new Date(first.getFullYear(), first.getMonth(), i + 1);
        const iso = toIso(date);
        return { iso, number: i + 1, weekend: date.getDay() % 6 === 0, away: awayOn(iso) };
    }),
);

const selected = ref(isThisMonth ? props.today : props.month);
const selectedAway = computed(() => awayOn(selected.value));
const longDay = (iso: string) =>
    toDate(iso).toLocaleDateString('id-ID', { weekday: 'long', day: 'numeric', month: 'long', year: 'numeric' });

const people = computed(() => {
    const map = new Map<number, { name: string; leaves: Away[] }>();
    for (const leave of shown.value) {
        const person = map.get(leave.employee_id) ?? { name: leave.name, leaves: [] };
        person.leaves.push(leave);
        map.set(leave.employee_id, person);
    }
    return [...map.entries()].map(([id, person]) => ({ id, ...person })).sort((a, b) => a.name.localeCompare(b.name));
});

const statusLabel = (leave: Away) => (leave.approved ? 'Disetujui' : 'Menunggu tanda tangan');
const tone = (leave: Away) =>
    leave.approved
        ? 'bg-emerald-100 text-emerald-900 dark:bg-emerald-900/50 dark:text-emerald-200'
        : 'bg-amber-100 text-amber-900 dark:bg-amber-900/50 dark:text-amber-200';
const dot = (leave: Away) => (leave.approved ? 'bg-emerald-500' : 'bg-amber-500');

const surface = 'rounded-3xl bg-white p-4 shadow-sm sm:p-6 dark:bg-zinc-900';
const round =
    'inline-flex h-11 w-11 items-center justify-center rounded-full text-zinc-700 transition-colors hover:bg-zinc-100 focus-visible:ring-2 focus-visible:ring-indigo-600 focus-visible:outline-none dark:text-zinc-300 dark:hover:bg-zinc-800';
</script>

<template>
    <div class="flex flex-col gap-6">
        <ScopeToggle v-if="is_lead" :scope="scope" :team-size="team_size" />

        <div class="flex flex-col gap-4 sm:flex-row sm:items-end sm:justify-between">
            <div class="flex flex-col gap-3">
                <h1 class="text-2xl font-semibold text-zinc-900 dark:text-zinc-100">Kalender Cuti</h1>
                <LeaveTabs active="calendar" :scope="scope" />
            </div>
            <label class="block sm:w-72">
                <span class="mb-1.5 block text-sm font-medium text-zinc-700 dark:text-zinc-300">Cari karyawan</span>
                <input
                    v-model="search"
                    type="search"
                    placeholder="Ketik nama"
                    class="h-11 w-full rounded-full bg-white px-4 text-base text-zinc-900 shadow-sm placeholder:text-zinc-500 focus:ring-2 focus:ring-indigo-600 focus:outline-none sm:text-sm dark:bg-zinc-900 dark:text-zinc-100"
                />
            </label>
        </div>

        <div class="grid items-start gap-6 lg:grid-cols-[minmax(0,1fr)_20rem]">
            <section :class="surface" aria-labelledby="calendar-month">
                <div class="mb-4 flex items-center justify-between gap-2">
                    <h2 id="calendar-month" class="text-lg font-semibold text-zinc-900 dark:text-zinc-100">
                        {{ title }}
                    </h2>
                    <div class="flex items-center gap-1">
                        <Link
                            v-if="!isThisMonth"
                            :href="scope === 'all' ? '/leave/calendar?scope=all' : '/leave/calendar'"
                            class="inline-flex h-11 items-center rounded-full px-4 text-sm font-medium text-indigo-700 hover:bg-indigo-50 focus-visible:ring-2 focus-visible:ring-indigo-600 focus-visible:outline-none dark:text-indigo-300 dark:hover:bg-indigo-950"
                        >
                            Bulan ini
                        </Link>
                        <Link :href="monthHref(-1)" :class="round" aria-label="Bulan sebelumnya">
                            <svg viewBox="0 0 24 24" class="h-5 w-5" fill="none" stroke="currentColor" stroke-width="2">
                                <path d="M15 5l-7 7 7 7" stroke-linecap="round" stroke-linejoin="round" />
                            </svg>
                        </Link>
                        <Link :href="monthHref(1)" :class="round" aria-label="Bulan berikutnya">
                            <svg viewBox="0 0 24 24" class="h-5 w-5" fill="none" stroke="currentColor" stroke-width="2">
                                <path d="M9 5l7 7-7 7" stroke-linecap="round" stroke-linejoin="round" />
                            </svg>
                        </Link>
                    </div>
                </div>

                <div class="grid grid-cols-7 gap-1 text-center text-xs font-medium text-zinc-500" aria-hidden="true">
                    <span v-for="day in WEEKDAYS" :key="day" class="py-1">{{ day }}</span>
                </div>
                <div class="grid grid-cols-7 gap-1">
                    <span v-for="n in blanks" :key="`blank-${n}`" />
                    <button
                        v-for="day in days"
                        :key="day.iso"
                        type="button"
                        :aria-pressed="selected === day.iso"
                        :aria-label="`${longDay(day.iso)}, ${day.away.length} orang cuti`"
                        class="flex min-h-14 min-w-0 flex-col items-stretch gap-1 rounded-2xl p-1.5 text-left transition-colors duration-150 focus-visible:ring-2 focus-visible:ring-indigo-600 focus-visible:outline-none sm:min-h-24"
                        :class="
                            selected === day.iso
                                ? 'bg-indigo-50 dark:bg-indigo-950/60'
                                : 'hover:bg-zinc-100 dark:hover:bg-zinc-800/70'
                        "
                        @click="selected = day.iso"
                    >
                        <span
                            class="flex h-7 w-7 items-center justify-center self-center rounded-full text-sm tabular-nums sm:self-start"
                            :class="
                                day.iso === today
                                    ? 'bg-indigo-600 font-semibold text-white'
                                    : day.weekend
                                      ? 'text-zinc-500'
                                      : 'text-zinc-900 dark:text-zinc-100'
                            "
                        >
                            {{ day.number }}
                        </span>
                        <span class="flex justify-center gap-0.5 sm:hidden">
                            <span
                                v-for="leave in day.away.slice(0, 3)"
                                :key="leave.id"
                                class="h-1.5 w-1.5 rounded-full"
                                :class="dot(leave)"
                            />
                        </span>
                        <span class="hidden flex-col gap-1 sm:flex">
                            <span
                                v-for="leave in day.away.slice(0, 2)"
                                :key="leave.id"
                                class="truncate rounded-full px-2 py-0.5 text-xs font-medium"
                                :class="tone(leave)"
                            >
                                {{ leave.name }}
                            </span>
                            <span v-if="day.away.length > 2" class="px-2 text-xs text-zinc-500">
                                +{{ day.away.length - 2 }} lagi
                            </span>
                        </span>
                    </button>
                </div>

                <div class="mt-4 flex flex-wrap gap-4 text-xs text-zinc-600 dark:text-zinc-400">
                    <span class="flex items-center gap-1.5">
                        <span class="h-2 w-2 rounded-full bg-emerald-500" /> Disetujui
                    </span>
                    <span class="flex items-center gap-1.5">
                        <span class="h-2 w-2 rounded-full bg-amber-500" /> Menunggu tanda tangan
                    </span>
                </div>
            </section>

            <section :class="[surface, 'lg:sticky lg:top-6']" aria-live="polite">
                <h2 class="text-sm font-semibold text-zinc-900 dark:text-zinc-100">{{ longDay(selected) }}</h2>
                <p class="mt-0.5 text-sm text-zinc-500">
                    {{ selectedAway.length ? `${selectedAway.length} orang cuti` : 'Tidak ada yang cuti' }}
                </p>
                <ul class="mt-4 flex flex-col gap-4">
                    <li v-for="leave in selectedAway" :key="leave.id" class="flex gap-3">
                        <span
                            class="flex h-10 w-10 shrink-0 items-center justify-center rounded-full text-xs font-semibold"
                            :class="tone(leave)"
                            aria-hidden="true"
                        >
                            {{ initials(leave.name) }}
                        </span>
                        <div class="min-w-0 text-sm">
                            <p class="font-medium text-zinc-900 dark:text-zinc-100">{{ leave.name }}</p>
                            <p class="text-zinc-600 dark:text-zinc-400">
                                {{ formatRange(leave.start_date, leave.end_date) }}
                            </p>
                            <p class="text-xs text-zinc-500">
                                {{ statusLabel(leave) }} · Pengganti: {{ leave.replacement_name }}
                            </p>
                        </div>
                    </li>
                </ul>
            </section>
        </div>

        <section :class="surface" aria-labelledby="people-title">
            <h2 id="people-title" class="text-lg font-semibold text-zinc-900 dark:text-zinc-100">
                Cuti per karyawan, {{ title }}
            </h2>
            <p v-if="!people.length" class="mt-2 text-sm text-zinc-500">
                {{ search ? 'Tidak ada karyawan dengan nama itu yang cuti bulan ini.' : 'Belum ada cuti bulan ini.' }}
            </p>
            <ul class="mt-2 divide-y divide-zinc-100 dark:divide-zinc-800">
                <li v-for="person in people" :key="person.id" class="grid gap-2 py-4 sm:grid-cols-[14rem_1fr]">
                    <p class="text-sm font-medium text-zinc-900 dark:text-zinc-100">{{ person.name }}</p>
                    <ul class="flex flex-col gap-2">
                        <li
                            v-for="leave in person.leaves"
                            :key="leave.id"
                            class="flex flex-wrap items-center gap-x-3 gap-y-1 text-sm text-zinc-700 dark:text-zinc-300"
                        >
                            <span class="tabular-nums">{{ formatRange(leave.start_date, leave.end_date) }}</span>
                            <span class="text-zinc-500">{{ leave.total_days }} hari kerja</span>
                            <span class="rounded-full px-2 py-0.5 text-xs font-medium" :class="tone(leave)">
                                {{ statusLabel(leave) }}
                            </span>
                        </li>
                    </ul>
                </li>
            </ul>
        </section>
    </div>
</template>
