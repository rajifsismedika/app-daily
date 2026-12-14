<script setup lang="ts">
import { router } from '@inertiajs/vue3';
import { computed, nextTick, onBeforeUnmount, onMounted, reactive, ref, watch } from 'vue';

import BaseCheckbox from '@/components/ui/BaseCheckbox.vue';

import {
    DATE_FIELDS,
    UNASSIGNED,
    defaultStatusSelection,
    isDeletedStatus,
    sameSelection,
    statusBadgeClass,
    statusSelection,
    toQuery,
    type ChipKey,
    type DateRange,
    type TaskFilterOptions,
    type TaskFilterState,
    type QuickFilterDef,
    type QuickFilterKey,
    QUICK_FILTERS,
    resolveQuickFilterStatuses,
} from './filters';

/** The synced catalogue is already ~70 products and keeps growing; the list stays scrollable. */
const PRODUCT_RENDER_LIMIT = 200;

const props = withDefaults(
    defineProps<{
        filters: TaskFilterState;
        options: TaskFilterOptions;
        baseUrl: string;
        /**
         * `url` round-trips every change through the query string (server-side filtering).
         * `local` only emits: the page filters a list it already has (product task page).
         */
        mode?: 'url' | 'local';
        lockedProduct?: string;
        sortable?: boolean;
    }>(),
    { mode: 'url', lockedProduct: '', sortable: true },
);

const emit = defineEmits<{ change: [state: TaskFilterState] }>();

const SORTS = [
    { value: 'reported', label: 'Dilaporkan terbaru' },
    { value: 'status', label: 'Status' },
];

const CHIP_LABELS: Record<ChipKey, string> = {
    product: 'Produk',
    status: 'Status',
    assignee: 'Assignee',
    date: 'Tanggal',
};

const CHIP_BASE =
    'inline-flex h-8 items-center gap-1.5 rounded-md border px-2.5 text-sm transition-colors focus:outline-none focus-visible:ring-2 focus-visible:ring-indigo-500';
const CHIP_IDLE =
    'border-zinc-300 bg-white text-zinc-700 hover:bg-zinc-50 dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-300 dark:hover:bg-zinc-800';
const CHIP_ACTIVE =
    'border-indigo-300 bg-indigo-50 text-indigo-900 dark:border-indigo-800 dark:bg-indigo-950 dark:text-indigo-200';
const BADGE = 'rounded-full bg-indigo-600 px-1.5 text-[10px] font-semibold text-white dark:bg-indigo-500';
const PANEL =
    'absolute left-0 top-full z-30 mt-1 w-72 rounded-lg border border-zinc-200 bg-white p-2 shadow-lg dark:border-zinc-700 dark:bg-zinc-900';
const SEARCH_INPUT =
    'h-8 w-full rounded-md border border-zinc-300 bg-white px-2 text-sm text-zinc-900 placeholder:text-zinc-400 focus:border-indigo-500 focus:outline-none focus:ring-2 focus:ring-indigo-500 dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-100 dark:placeholder:text-zinc-500';
const LIST = 'max-h-64 overflow-y-auto';
const ROW = 'rounded px-1 hover:bg-zinc-50 dark:hover:bg-zinc-800';
const LINK = 'text-xs text-indigo-600 hover:text-indigo-900 dark:text-indigo-400 dark:hover:text-indigo-300';
const MUTED = 'text-xs text-zinc-500 hover:text-zinc-900 dark:hover:text-zinc-100';
const PRIMARY =
    'rounded-md bg-zinc-900 px-3 py-1.5 text-sm font-medium text-white hover:bg-zinc-700 disabled:cursor-not-allowed disabled:opacity-40 dark:bg-zinc-100 dark:text-zinc-900 dark:hover:bg-zinc-300';

const selected = reactive({
    product: [] as string[],
    status: [] as string[],
    assignee: [] as string[],
    q: '',
    dates: {} as Record<string, DateRange>,
    sort: 'reported',
    quickFilter: undefined as QuickFilterKey | undefined,
});

const search = reactive({ product: '', status: '', assignee: '' });
const dateDraft = reactive<Record<string, DateRange>>({});
const openChip = ref<ChipKey | null>(null);
const openAdvanced = ref(false);
const root = ref<HTMLElement | null>(null);
const searchInput = ref<HTMLInputElement | null>(null);

// localStorage persistence
const STORAGE_KEY = 'task-filter-bar-state';

function loadFilterState(): void {
    try {
        const stored = localStorage.getItem(STORAGE_KEY);
        if (stored) {
            const parsed = JSON.parse(stored);
            // Only restore URL-mode state; local mode manages its own state
            if (props.mode === 'url') {
                selected.product = parsed.product || [];
                selected.status = parsed.status || [];
                selected.assignee = parsed.assignee || [];
                selected.q = parsed.q || '';
                selected.dates = parsed.dates || {};
                selected.sort = parsed.sort || 'reported';
                selected.quickFilter = parsed.quickFilter;
                // Apply the loaded filter by navigating to the URL with query params
                apply();
            }
        }
    } catch {
        // Ignore localStorage errors
    }
}

function saveFilterState(): void {
    if (props.mode !== 'url') return;
    try {
        const state = {
            product: selected.product,
            status: selected.status,
            assignee: selected.assignee,
            q: selected.q,
            dates: selected.dates,
            sort: selected.sort,
            quickFilter: selected.quickFilter,
        };
        localStorage.setItem(STORAGE_KEY, JSON.stringify(state));
    } catch {
        // Ignore localStorage errors
    }
}

function applyQuickFilter(quickFilter: QuickFilterDef): void {
    // Resolve the quick filter's lowercase codes onto the server's actual status casing, otherwise
    // the selection never matches (`hold` vs `HOLD`) and the list filters down to nothing.
    selected.status = resolveQuickFilterStatuses(quickFilter, props.options.statuses);
    selected.quickFilter = quickFilter.key;
    // For Need FU, we also need to filter by blocked - this will be handled by the consumer
    apply();
    closeAdvanced();
}

// Employee directory data
interface EmployeeOption {
    id: number;
    name: string;
    taskmgr_user_id: string;
    taskmgr_username: string;
}

const employees = ref<EmployeeOption[]>([]);
const employeesLoading = ref(false);

// Fetch employee directory from API
async function loadEmployees(): Promise<void> {
    if (employees.value.length > 0) return;
    employeesLoading.value = true;
    try {
        const res = await fetch('/api/employees', {
            headers: { Accept: 'application/json' },
            credentials: 'same-origin',
        });
        if (res.ok) {
            employees.value = await res.json();
        }
    } catch {
        // Silently fail; assignee filter will fall back to raw IDs
    } finally {
        employeesLoading.value = false;
    }
}

// Build a map for quick lookup: taskmgr_user_id -> EmployeeOption
const employeeMap = computed(() => {
    const map = new Map<string, EmployeeOption>();
    for (const emp of employees.value) {
        map.set(emp.taskmgr_user_id, emp);
    }
    return map;
});

// The first run always seeds the checklist: an empty echo and the default status set serialize to
// the same query, so comparing params alone would leave the checklist blank.
let seeded = false;

watch(
    () => props.filters,
    (next) => {
        const incoming = paramsKey(toQuery(next, props.options.statuses));
        if (seeded && incoming === paramsKey(toQuery(selectedState(), props.options.statuses))) return;

        seeded = true;
        selected.product = [...next.product];
        selected.status = statusSelection(next.status, props.options.statuses);
        selected.assignee = [...next.assignee];
        selected.q = next.q;
        selected.sort = next.sort;
        selected.dates = cloneDates(next.dates);
    },
    { immediate: true, deep: true },
);

const statusIsFiltered = computed(
    () => !sameSelection(selected.status, defaultStatusSelection(props.options.statuses)),
);

const counts = computed<Record<ChipKey, number>>(() => ({
    product: selected.product.length,
    status: statusIsFiltered.value ? selected.status.length : 0,
    assignee: selected.assignee.length,
    date: Object.values(selected.dates).filter((range) => range.from || range.to).length,
}));

const productNames = computed(() => new Map(props.options.products.map((product) => [product.code, product.name])));

const summary = computed(() => {
    const parts: string[] = [];

    if (selected.q.trim()) parts.push(`Cari: "${selected.q.trim()}"`);
    if (selected.product.length > 0) {
        parts.push(`Produk: ${selected.product.map((code) => productNames.value.get(code) ?? code).join(', ')}`);
    }
    if (statusIsFiltered.value) parts.push(`Status: ${selected.status.join(', ')}`);
    if (selected.assignee.length > 0) {
        parts.push(
            `Assignee: ${selected.assignee.map((id) => (id === UNASSIGNED ? 'Belum ditugaskan' : id)).join(', ')}`,
        );
    }
    for (const field of DATE_FIELDS) {
        const range = selected.dates[field.key];
        if (!range || (!range.from && !range.to)) continue;
        parts.push(`${field.label}: ${shortDate(range.from)} → ${shortDate(range.to)}`);
    }

    return parts;
});

const productRows = computed(() => {
    const term = search.product.trim().toLowerCase();
    const chosen = new Set(selected.product);

    return props.options.products
        .filter(
            (product) =>
                !term || product.code.toLowerCase().includes(term) || product.name.toLowerCase().includes(term),
        )
        .sort((left, right) => {
            const rank = Number(chosen.has(right.code)) - Number(chosen.has(left.code));
            return rank || left.name.localeCompare(right.name, 'id');
        });
});

const visibleProducts = computed(() => productRows.value.slice(0, PRODUCT_RENDER_LIMIT));

const statusRows = computed(() => {
    const term = search.status.trim().toLowerCase();
    return props.options.statuses.filter((status) => !term || status.toLowerCase().includes(term));
});

// Assignee rows: employees with taskmgr_user_id in directory, plus raw IDs from cache not in directory
const assigneeRows = computed(() => {
    const term = search.assignee.trim().toLowerCase();
    const map = employeeMap.value;

    // Split cache assignees into those in directory and those not
    const inDirectory: EmployeeOption[] = [];
    const notInDirectory: string[] = [];

    for (const id of props.options.assignees) {
        const emp = map.get(id);
        if (emp) {
            inDirectory.push(emp);
        } else {
            notInDirectory.push(id);
        }
    }

    // Sort directory employees by name
    inDirectory.sort((a, b) => a.name.localeCompare(b.name, 'id'));

    // Filter by search term (name OR taskmgr_user_id)
    const filteredDirectory = inDirectory.filter(
        (emp) =>
            !term ||
            emp.name.toLowerCase().includes(term) ||
            emp.taskmgr_user_id.toLowerCase().includes(term) ||
            emp.taskmgr_username.toLowerCase().includes(term),
    );

    const filteredRaw = notInDirectory.filter((id) => !term || id.toLowerCase().includes(term));

    // Return combined: directory employees first, then raw IDs
    return [
        ...filteredDirectory.map((emp) => ({ type: 'employee' as const, emp })),
        ...filteredRaw.map((id) => ({ type: 'raw' as const, id })),
    ];
});

const dateError = computed(() => {
    for (const field of DATE_FIELDS) {
        const range = dateDraft[field.key];
        if (range?.from && range.to && range.from > range.to) {
            return `Tanggal "dari" ${field.label.toLowerCase()} harus sebelum "sampai".`;
        }
    }

    return '';
});

function shortDate(value: string): string {
    if (!value) return '…';

    return new Intl.DateTimeFormat('id-ID', { day: '2-digit', month: 'short' }).format(new Date(`${value}T00:00:00`));
}

let searchTimer: number | undefined;

function selectedState(): TaskFilterState {
    return {
        product: [...selected.product],
        status: [...selected.status],
        assignee: [...selected.assignee],
        q: selected.q,
        dates: cloneDates(selected.dates),
        sort: selected.sort,
    };
}

function paramsKey(params: Record<string, string>): string {
    return new URLSearchParams(params).toString();
}

/** Applies the current selection: a URL visit when the server filters, an emit when the page does. */
function apply(): void {
    const state = selectedState();

    if (props.mode === 'local') {
        emit('change', state);
        return;
    }

    router.get(props.baseUrl, toQuery(state, props.options.statuses), {
        preserveState: true,
        preserveScroll: true,
        replace: true,
    });
    saveFilterState();
}

function onSearchInput(value: string): void {
    selected.q = value;
    window.clearTimeout(searchTimer);
    searchTimer = window.setTimeout(apply, 300);
}

function toggleChip(key: ChipKey): void {
    if (openChip.value === key) {
        closePopover();
        return;
    }

    openChip.value = key;
    search.product = '';
    search.status = '';
    search.assignee = '';
    if (key === 'date') resetDateDraft();

    void nextTick(() => searchInput.value?.focus());
}

function closePopover(restoreFocus = false): void {
    const key = openChip.value;
    openChip.value = null;

    if (restoreFocus && key) document.getElementById(`task-filter-chip-${key}`)?.focus();
}

function closeAdvanced(): void {
    openAdvanced.value = false;
}

function toggleProduct(code: string): void {
    selected.product = selected.product.includes(code)
        ? selected.product.filter((item) => item !== code)
        : [...selected.product, code];
    apply();
}

function selectAllProducts(): void {
    selected.product = props.options.products.map((product) => product.code);
    apply();
}

function clearProducts(): void {
    selected.product = [];
    apply();
}

function toggleStatus(status: string): void {
    const next = selected.status.includes(status)
        ? selected.status.filter((item) => item !== status)
        : [...selected.status, status];

    // The server has no "no status" filter, so an empty checklist falls back to its default set.
    selected.status = next.length > 0 ? next : defaultStatusSelection(props.options.statuses);
    apply();
}

function selectAllStatuses(): void {
    selected.status = [...props.options.statuses];
    apply();
}

function clearStatuses(): void {
    selected.status = defaultStatusSelection(props.options.statuses);
    apply();
}

function toggleAssignee(id: string): void {
    selected.assignee = selected.assignee.includes(id)
        ? selected.assignee.filter((item) => item !== id)
        : [...selected.assignee, id];
    apply();
}

function selectAllAssignees(): void {
    // Select all from both directory and raw IDs, plus unassigned
    const map = employeeMap.value;
    const allIds = [
        ...props.options.assignees.filter((id) => map.has(id)).map((id) => id),
        ...props.options.assignees.filter((id) => !map.has(id)),
        UNASSIGNED,
    ];
    selected.assignee = allIds;
    apply();
}

function clearAssignees(): void {
    selected.assignee = [];
    apply();
}

function resetDateDraft(): void {
    for (const field of DATE_FIELDS) {
        const range = selected.dates[field.key];
        dateDraft[field.key] = { from: range?.from ?? '', to: range?.to ?? '' };
    }
}

function applyDates(): void {
    if (dateError.value) return;

    for (const field of DATE_FIELDS) {
        const range = dateDraft[field.key];
        if (range?.from || range?.to) selected.dates[field.key] = { from: range.from, to: range.to };
        else delete selected.dates[field.key];
    }

    closePopover();
    apply();
}

function clearDates(): void {
    for (const field of DATE_FIELDS) {
        delete selected.dates[field.key];
        dateDraft[field.key] = { from: '', to: '' };
    }

    closePopover();
    apply();
}

function resetFilters(): void {
    selected.product = [];
    selected.status = defaultStatusSelection(props.options.statuses);
    selected.assignee = [];
    selected.q = '';
    selected.dates = {};
    apply();
}

function cloneDates(dates: Record<string, DateRange>): Record<string, DateRange> {
    const copy: Record<string, DateRange> = {};

    for (const field of DATE_FIELDS) {
        const range = dates[field.key];
        if (range?.from || range?.to) copy[field.key] = { from: range.from ?? '', to: range.to ?? '' };
    }

    return copy;
}

function handlePointerDown(event: PointerEvent): void {
    if (!root.value?.contains(event.target as Node)) {
        closePopover();
        closeAdvanced();
    }
}

function handleKeydown(event: KeyboardEvent): void {
    if (event.key === 'Escape') {
        if (openChip.value) {
            event.stopPropagation();
            closePopover(true);
        } else if (openAdvanced.value) {
            event.stopPropagation();
            closeAdvanced();
        }
    }
}

watch(openChip, (open) => {
    if (open) {
        document.addEventListener('pointerdown', handlePointerDown);
        document.addEventListener('keydown', handleKeydown);
    } else if (!openAdvanced.value) {
        document.removeEventListener('pointerdown', handlePointerDown);
        document.removeEventListener('keydown', handleKeydown);
    }
});

watch(openAdvanced, (open) => {
    if (open) {
        document.addEventListener('pointerdown', handlePointerDown);
        document.addEventListener('keydown', handleKeydown);
    } else if (!openChip.value) {
        document.removeEventListener('pointerdown', handlePointerDown);
        document.removeEventListener('keydown', handleKeydown);
    }
});

onBeforeUnmount(() => {
    window.clearTimeout(searchTimer);
    document.removeEventListener('pointerdown', handlePointerDown);
    document.removeEventListener('keydown', handleKeydown);
});

// Load employees and filter state on mount
onMounted(() => {
    loadEmployees();
    loadFilterState();
});
</script>

<template>
    <div
        ref="root"
        class="flex flex-col gap-2 rounded-lg border border-zinc-200 bg-white p-3 dark:border-zinc-800 dark:bg-zinc-900"
    >
        <div class="flex flex-wrap items-center gap-2">
            <input
                :value="selected.q"
                type="search"
                placeholder="Cari ID, judul, assignee"
                aria-label="Cari task"
                class="h-8 w-full min-w-40 flex-1 rounded-md border border-zinc-300 bg-white px-2 text-sm text-zinc-900 placeholder:text-zinc-400 focus:border-indigo-500 focus:outline-none focus:ring-2 focus:ring-indigo-500 sm:w-auto dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-100 dark:placeholder:text-zinc-500"
                @input="onSearchInput(($event.target as HTMLInputElement).value)"
            />

            <span
                v-if="lockedProduct"
                class="inline-flex h-8 items-center gap-1.5 rounded-md border border-zinc-200 bg-zinc-50 px-2.5 text-sm text-zinc-600 dark:border-zinc-700 dark:bg-zinc-800/60 dark:text-zinc-300"
            >
                Produk
                <span class="font-mono text-xs">{{ lockedProduct }}</span>
            </span>

            <div v-else class="relative">
                <button
                    id="task-filter-chip-product"
                    type="button"
                    aria-haspopup="true"
                    :aria-expanded="openChip === 'product'"
                    :class="[CHIP_BASE, counts.product > 0 ? CHIP_ACTIVE : CHIP_IDLE]"
                    @click="toggleChip('product')"
                >
                    {{ CHIP_LABELS.product }}
                    <span v-if="counts.product > 0" :class="BADGE">{{ counts.product }}</span>
                    <svg class="h-3 w-3 opacity-60" fill="none" stroke="currentColor" viewBox="0 0 24 24">
                        <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M19 9l-7 7-7-7" />
                    </svg>
                </button>

                <div v-if="openChip === 'product'" :class="PANEL" role="dialog" aria-label="Filter produk">
                    <div class="flex items-center gap-1 pb-2">
                        <input
                            ref="searchInput"
                            v-model="search.product"
                            type="search"
                            placeholder="Cari kode atau nama"
                            aria-label="Cari produk"
                            :class="SEARCH_INPUT"
                        />
                        <button type="button" :class="MUTED" aria-label="Tutup" @click="closePopover(true)">✕</button>
                    </div>

                    <div class="flex items-center justify-between px-1 pb-1">
                        <button type="button" :class="LINK" @click="selectAllProducts">Pilih semua</button>
                        <button type="button" :class="MUTED" @click="clearProducts">Kosongkan</button>
                    </div>

                    <div :class="LIST">
                        <div v-for="product in visibleProducts" :key="product.code" :class="ROW">
                            <BaseCheckbox
                                :model-value="selected.product.includes(product.code)"
                                class="w-full py-1"
                                @update:model-value="toggleProduct(product.code)"
                            >
                                <span class="min-w-0 flex-1 truncate">{{ product.name }}</span>
                                <span class="shrink-0 font-mono text-[11px] text-zinc-400">{{ product.code }}</span>
                            </BaseCheckbox>
                        </div>

                        <p v-if="productRows.length === 0" class="px-1 py-2 text-xs text-zinc-500">
                            Tidak ada produk yang cocok.
                        </p>
                        <p
                            v-else-if="productRows.length > visibleProducts.length"
                            class="px-1 py-2 text-xs text-zinc-500"
                        >
                            Menampilkan {{ visibleProducts.length }} dari {{ productRows.length }} produk — persempit
                            pencarian.
                        </p>
                    </div>
                </div>
            </div>

            <div class="relative">
                <button
                    id="task-filter-chip-status"
                    type="button"
                    aria-haspopup="true"
                    :aria-expanded="openChip === 'status'"
                    :class="[CHIP_BASE, counts.status > 0 ? CHIP_ACTIVE : CHIP_IDLE]"
                    @click="toggleChip('status')"
                >
                    {{ CHIP_LABELS.status }}
                    <span v-if="counts.status > 0" :class="BADGE">{{ counts.status }}</span>
                    <svg class="h-3 w-3 opacity-60" fill="none" stroke="currentColor" viewBox="0 0 24 24">
                        <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M19 9l-7 7-7-7" />
                    </svg>
                </button>

                <div v-if="openChip === 'status'" :class="PANEL" role="dialog" aria-label="Filter status">
                    <div class="flex items-center gap-1 pb-2">
                        <input
                            ref="searchInput"
                            v-model="search.status"
                            type="search"
                            placeholder="Cari status"
                            aria-label="Cari status"
                            :class="SEARCH_INPUT"
                        />
                        <button type="button" :class="MUTED" aria-label="Tutup" @click="closePopover(true)">✕</button>
                    </div>

                    <div class="flex items-center justify-between px-1 pb-1">
                        <button type="button" :class="LINK" @click="selectAllStatuses">Pilih semua</button>
                        <button type="button" :class="MUTED" @click="clearStatuses">Kosongkan</button>
                    </div>

                    <div :class="LIST">
                        <div v-for="status in statusRows" :key="status" :class="ROW">
                            <BaseCheckbox
                                :model-value="selected.status.includes(status)"
                                class="w-full py-1"
                                @update:model-value="toggleStatus(status)"
                            >
                                <span
                                    class="inline-flex items-center rounded-full px-2 py-0.5 text-[11px] font-medium"
                                    :class="statusBadgeClass(status)"
                                >
                                    {{ status }}
                                </span>
                                <span v-if="isDeletedStatus(status)" class="ml-auto shrink-0 text-[10px] text-zinc-400">
                                    bawaan: tersembunyi
                                </span>
                            </BaseCheckbox>
                        </div>
                    </div>

                    <p class="px-1 pt-1 text-[11px] leading-snug text-zinc-500 dark:text-zinc-400">
                        Tercentang = ditampilkan. Status DELETED tidak dicentang secara bawaan.
                    </p>
                </div>
            </div>

            <div class="relative">
                <button
                    id="task-filter-chip-assignee"
                    type="button"
                    aria-haspopup="true"
                    :aria-expanded="openChip === 'assignee'"
                    :class="[CHIP_BASE, counts.assignee > 0 ? CHIP_ACTIVE : CHIP_IDLE]"
                    @click="toggleChip('assignee')"
                >
                    {{ CHIP_LABELS.assignee }}
                    <span v-if="counts.assignee > 0" :class="BADGE">{{ counts.assignee }}</span>
                    <svg class="h-3 w-3 opacity-60" fill="none" stroke="currentColor" viewBox="0 0 24 24">
                        <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M19 9l-7 7-7-7" />
                    </svg>
                </button>

                <div v-if="openChip === 'assignee'" :class="PANEL" role="dialog" aria-label="Filter assignee">
                    <div class="flex items-center gap-1 pb-2">
                        <input
                            ref="searchInput"
                            v-model="search.assignee"
                            type="search"
                            placeholder="Cari nama atau ID"
                            aria-label="Cari assignee"
                            :class="SEARCH_INPUT"
                        />
                        <button type="button" :class="MUTED" aria-label="Tutup" @click="closePopover(true)">✕</button>
                    </div>

                    <div class="flex items-center justify-between px-1 pb-1">
                        <button type="button" :class="LINK" @click="selectAllAssignees">Pilih semua</button>
                        <button type="button" :class="MUTED" @click="clearAssignees">Kosongkan</button>
                    </div>

                    <div :class="LIST">
                        <div :class="ROW">
                            <BaseCheckbox
                                :model-value="selected.assignee.includes(UNASSIGNED)"
                                class="w-full py-1"
                                @update:model-value="toggleAssignee(UNASSIGNED)"
                            >
                                <span class="flex-1 italic">Belum ditugaskan</span>
                            </BaseCheckbox>
                        </div>

                        <template
                            v-for="item in assigneeRows"
                            :key="item.type === 'employee' ? item.emp.taskmgr_user_id : item.id"
                        >
                            <div v-if="item.type === 'employee'" :class="ROW">
                                <BaseCheckbox
                                    :model-value="selected.assignee.includes(item.emp.taskmgr_user_id)"
                                    class="w-full py-1"
                                    @update:model-value="toggleAssignee(item.emp.taskmgr_user_id)"
                                >
                                    <span class="min-w-0 flex-1 truncate">{{ item.emp.name }}</span>
                                    <span class="shrink-0 font-mono text-[11px] text-zinc-400">{{
                                        item.emp.taskmgr_user_id
                                    }}</span>
                                </BaseCheckbox>
                            </div>
                            <div v-else :class="ROW">
                                <BaseCheckbox
                                    :model-value="selected.assignee.includes(item.id)"
                                    class="w-full py-1"
                                    @update:model-value="toggleAssignee(item.id)"
                                >
                                    <span class="min-w-0 flex-1 truncate font-mono text-xs">{{ item.id }}</span>
                                    <span class="shrink-0 text-[11px] text-zinc-400 italic">(tidak di direktori)</span>
                                </BaseCheckbox>
                            </div>
                        </template>

                        <p v-if="assigneeRows.length === 0" class="px-1 py-2 text-xs text-zinc-500">
                            Tidak ada assignee yang cocok.
                        </p>
                    </div>
                </div>
            </div>

            <div class="relative">
                <button
                    id="task-filter-chip-date"
                    type="button"
                    aria-haspopup="true"
                    :aria-expanded="openChip === 'date'"
                    :class="[CHIP_BASE, counts.date > 0 ? CHIP_ACTIVE : CHIP_IDLE]"
                    @click="toggleChip('date')"
                >
                    {{ CHIP_LABELS.date }}
                    <span v-if="counts.date > 0" :class="BADGE">{{ counts.date }}</span>
                    <svg class="h-3 w-3 opacity-60" fill="none" stroke="currentColor" viewBox="0 0 24 24">
                        <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M19 9l-7 7-7-7" />
                    </svg>
                </button>

                <div v-if="openChip === 'date'" :class="PANEL" role="dialog" aria-label="Filter tanggal">
                    <div v-for="field in DATE_FIELDS" :key="field.key" class="space-y-1 px-1 pb-2">
                        <p class="text-xs font-medium text-zinc-500 dark:text-zinc-400">
                            Tanggal {{ field.label.toLowerCase() }}
                        </p>
                        <div class="grid grid-cols-2 gap-2">
                            <label class="block text-[11px] text-zinc-500 dark:text-zinc-400">
                                Dari
                                <input
                                    v-model="dateDraft[field.key].from"
                                    type="date"
                                    class="mt-0.5 w-full rounded-md border border-zinc-300 bg-white px-2 py-1 text-sm text-zinc-900 focus:border-indigo-500 focus:outline-none focus:ring-2 focus:ring-indigo-500 dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-100"
                                />
                            </label>
                            <label class="block text-[11px] text-zinc-500 dark:text-zinc-400">
                                Sampai
                                <input
                                    v-model="dateDraft[field.key].to"
                                    type="date"
                                    class="mt-0.5 w-full rounded-md border border-zinc-300 bg-white px-2 py-1 text-sm text-zinc-900 focus:border-indigo-500 focus:outline-none focus:ring-2 focus:ring-indigo-500 dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-100"
                                />
                            </label>
                        </div>
                    </div>

                    <p v-if="dateError" class="px-1 pb-2 text-[11px] text-red-600 dark:text-red-400">{{ dateError }}</p>

                    <div class="flex items-center justify-between px-1">
                        <button type="button" :class="MUTED" @click="clearDates">Hapus</button>
                        <button type="button" :class="PRIMARY" :disabled="Boolean(dateError)" @click="applyDates">
                            Terapkan
                        </button>
                    </div>
                </div>
            </div>

            <!-- Advanced Filter Button -->
            <div class="relative">
                <button
                    type="button"
                    :aria-expanded="openAdvanced"
                    class="inline-flex h-8 items-center gap-1.5 rounded-md border px-2.5 text-sm font-medium transition-colors focus:outline-none focus-visible:ring-2 focus-visible:ring-indigo-500 border-zinc-300 bg-white text-zinc-700 hover:bg-zinc-50 dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-300 dark:hover:bg-zinc-800"
                    @click="openAdvanced = !openAdvanced"
                >
                    <svg class="h-4 w-4" fill="none" stroke="currentColor" viewBox="0 0 24 24">
                        <path
                            stroke-linecap="round"
                            stroke-linejoin="round"
                            stroke-width="2"
                            d="M3 4a1 1 0 011-1h16a1 1 0 011 1v2.586a1 1 0 01-.293.707l-6.414 6.414a1 1 0 00-.293.707V17l-4 4v-6.586a1 1 0 00-.293-.707L3.293 7.293A1 1 0 013 6.586V4z"
                        />
                        <path
                            stroke-linecap="round"
                            stroke-linejoin="round"
                            stroke-width="2"
                            d="M9 18a1 1 0 001-1v-2.586a1 1 0 01.293-.707l6.414-6.414a1 1 0 00.293-.707V5l4-4v6.586a1 1 0 00.293.707l6.414 6.414a1 1 0 01-.293.707V17a1 1 0 01-1 1h-2"
                        />
                    </svg>
                    Lanjutan
                </button>

                <div
                    v-if="openAdvanced"
                    class="absolute right-0 top-full z-30 mt-1 w-80 rounded-lg border border-zinc-200 bg-white p-3 shadow-lg dark:border-zinc-700 dark:bg-zinc-900"
                    role="dialog"
                    aria-label="Filter lanjutan"
                >
                    <div class="flex items-center justify-between mb-2">
                        <h4 class="font-medium text-zinc-900 dark:text-zinc-100">Filter Cepat</h4>
                        <button
                            type="button"
                            class="text-zinc-500 hover:text-zinc-700 dark:hover:text-zinc-300"
                            @click="closeAdvanced"
                        >
                            ✕
                        </button>
                    </div>
                    <p class="text-xs text-zinc-500 dark:text-zinc-400 mb-3">
                        Pilih preset untuk memfilter status task:
                    </p>
                    <div class="space-y-2">
                        <button
                            v-for="qf in QUICK_FILTERS"
                            :key="qf.key"
                            type="button"
                            class="w-full text-left rounded-md border px-3 py-2 text-sm transition-colors focus:outline-none focus-visible:ring-2 focus-visible:ring-indigo-500 border-zinc-200 bg-white text-zinc-700 hover:bg-zinc-50 dark:border-zinc-700 dark:bg-zinc-800 dark:text-zinc-300 dark:hover:bg-zinc-700"
                            @click="applyQuickFilter(qf)"
                        >
                            <div class="font-medium">{{ qf.label }}</div>
                            <div class="text-[11px] text-zinc-500 dark:text-zinc-400">{{ qf.description }}</div>
                        </button>
                    </div>
                    <div class="mt-3 pt-3 border-t border-zinc-100 dark:border-zinc-800">
                        <p class="text-xs text-zinc-500 dark:text-zinc-400">
                            Catatan: Filter <strong>Butuh Follow Up</strong> termasuk task dengan status HOLD dan flag
                            manual <strong>Blocked</strong>.
                        </p>
                    </div>
                </div>
            </div>

            <select
                v-if="sortable"
                v-model="selected.sort"
                aria-label="Urutkan task"
                class="h-8 rounded-md border border-zinc-300 bg-white px-2 text-sm text-zinc-900 focus:border-indigo-500 focus:outline-none focus:ring-2 focus:ring-indigo-500 sm:ml-auto dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-100"
                @change="apply"
            >
                <option v-for="option in SORTS" :key="option.value" :value="option.value">{{ option.label }}</option>
            </select>
        </div>

        <div
            v-if="summary.length > 0"
            class="flex flex-wrap items-center gap-x-2 gap-y-1 border-t border-zinc-100 pt-2 text-xs text-zinc-600 dark:border-zinc-800 dark:text-zinc-400"
        >
            <p class="min-w-0 flex-1">{{ summary.join(' · ') }}</p>
            <button type="button" :class="LINK" @click="resetFilters">Reset</button>
        </div>
    </div>
</template>
