/**
 * Shared contract for the task list filters.
 *
 * The server owns filtering: multi-values travel comma separated (`?product=A,B`) because the
 * framework only reads the last repeated query parameter. The bar and both task pages build their
 * query strings from here so they cannot drift apart.
 */

export const UNASSIGNED = '__unassigned__';
export const ALL_STATUSES = '__all__';
const DELETED_STATUS = 'deleted';
const DEFAULT_SORT = 'reported';

export interface ProductOption {
    code: string;
    name: string;
}

export interface TaskFilterOptions {
    products: ProductOption[];
    statuses: string[];
    assignees: string[];
}

/** Echo of the applied filters, exactly as `tasks::index` sends it back. */
export interface TaskFiltersEcho {
    product: string[];
    status: string[];
    assignee: string[];
    q: string;
    reported_from: string | null;
    reported_to: string | null;
    sort: string;
}

export interface DateRange {
    from: string;
    to: string;
}

export interface DateField {
    key: string;
    label: string;
}

/**
 * Date ranges the bar can filter on. Each entry maps to `<key>_from` / `<key>_to` query params, so
 * adding `taken`, `dev_done` or `qc_done` later is one entry here plus server support.
 */
export const DATE_FIELDS: DateField[] = [{ key: 'reported', label: 'Dilaporkan' }];

/** Canonical state the bar edits: concrete selections, dates keyed by `DATE_FIELDS`. */
export interface TaskFilterState {
    product: string[];
    status: string[];
    assignee: string[];
    q: string;
    dates: Record<string, DateRange>;
    sort: string;
    /** Quick filter preset applied (for UI indication only) */
    quickFilter?: QuickFilterKey;
}

export type ChipKey = 'product' | 'status' | 'assignee' | 'date';

/** Quick filter presets for common workflows */
export type QuickFilterKey = 'need_dev' | 'done_dev' | 'need_fu';

export interface QuickFilterDef {
    key: QuickFilterKey;
    label: string;
    description: string;
    statuses: string[];
    /** For Need FU - also includes blocked flag */
    includeBlocked?: boolean;
}

export const QUICK_FILTERS: QuickFilterDef[] = [
    {
        key: 'need_dev',
        label: 'Butuh Development',
        description: 'Task yang perlu dikerjakan (HOLD, IN_DEV, REPORTED)',
        statuses: ['hold', 'in_dev', 'reported'],
    },
    {
        key: 'done_dev',
        label: 'Selesai Development',
        description: 'Task yang sudah selesai dev (DEV_DONE, QA_IN_PROGRESS, QA_DONE, QC_IN_PROGRESS, QC_DONE)',
        statuses: ['dev_done', 'qa_in_progress', 'qa_done', 'qc_in_progress', 'qc_done'],
    },
    {
        key: 'need_fu',
        label: 'Butuh Follow Up',
        description: 'Task yang butuh follow up (HOLD, Blocked manual flag)',
        statuses: ['hold'],
        includeBlocked: true,
    },
];

/**
 * Maps a quick filter's lowercase status codes onto the concrete status values the server actually
 * reports (which are usually uppercase, e.g. `HOLD`, `OPEN`). Matching is case-insensitive so a
 * quick filter works regardless of the casing TaskMgr stores.
 */
export function resolveQuickFilterStatuses(quickFilter: QuickFilterDef, statuses: string[]): string[] {
    const byLower = new Map(statuses.map((status) => [status.toLowerCase(), status]));
    const resolved = quickFilter.statuses
        .map((code) => byLower.get(code.toLowerCase()))
        .filter((status): status is string => Boolean(status));

    return [...new Set(resolved)];
}

export function isDeletedStatus(status: string): boolean {
    return status.toLowerCase() === DELETED_STATUS;
}

/** The server shows everything except DELETED while no status filter is applied. */
export function defaultStatusSelection(statuses: string[]): string[] {
    return statuses.filter((status) => !isDeletedStatus(status));
}

export function sameSelection(left: string[], right: string[]): boolean {
    return left.length === right.length && left.every((value) => right.includes(value));
}

/** Turns the echoed `status` param into the concrete checked list the checklist renders. */
export function statusSelection(status: string[], statuses: string[]): string[] {
    if (status.some((value) => value.toLowerCase() === ALL_STATUSES)) return [...statuses];
    if (status.length === 0) return defaultStatusSelection(statuses);

    return [...status];
}

export function statusBadgeClass(status: string): string {
    switch (status.toLowerCase()) {
        case 'reported':
            return 'bg-gray-100 text-gray-800 dark:bg-gray-900/30 dark:text-gray-400';
        case 'in_dev':
            return 'bg-blue-100 text-blue-800 dark:bg-blue-900/30 dark:text-blue-400';
        case 'dev_done':
            return 'bg-purple-100 text-purple-800 dark:bg-purple-900/30 dark:text-purple-400';
        case 'qa_in_progress':
            return 'bg-amber-100 text-amber-800 dark:bg-amber-900/30 dark:text-amber-400';
        case 'qa_done':
            return 'bg-yellow-100 text-yellow-800 dark:bg-yellow-900/30 dark:text-yellow-400';
        case 'qc_in_progress':
            return 'bg-cyan-100 text-cyan-800 dark:bg-cyan-900/30 dark:text-cyan-400';
        case 'qc_done':
            return 'bg-emerald-100 text-emerald-800 dark:bg-emerald-900/30 dark:text-emerald-400';
        case 'hold':
            return 'bg-orange-100 text-orange-800 dark:bg-orange-900/30 dark:text-orange-400';
        case 'deleted':
            return 'bg-red-100 text-red-800 dark:bg-red-900/30 dark:text-red-400';
        default:
            return 'bg-zinc-100 text-zinc-700 dark:bg-zinc-800 dark:text-zinc-300';
    }
}

export function emptyFilterState(): TaskFilterState {
    return {
        product: [],
        status: [],
        assignee: [],
        q: '',
        dates: {},
        sort: DEFAULT_SORT,
    };
}

export function stateFromEcho(echo: TaskFiltersEcho): TaskFilterState {
    const dates: Record<string, DateRange> = {};
    const echoed: Record<string, { from: string | null; to: string | null }> = {
        reported: { from: echo.reported_from, to: echo.reported_to },
    };

    for (const field of DATE_FIELDS) {
        const range = echoed[field.key];
        if (range?.from || range?.to) dates[field.key] = { from: range.from ?? '', to: range.to ?? '' };
    }

    return {
        product: [...echo.product],
        status: [...echo.status],
        assignee: [...echo.assignee],
        q: echo.q,
        dates,
        sort: echo.sort,
    };
}

/** Rebuilds the currently applied query string, e.g. for pagination links and the TSV export. */
export function queryFromEcho(echo: TaskFiltersEcho): Record<string, string> {
    const params: Record<string, string> = {};

    if (echo.product.length > 0) params.product = echo.product.join(',');
    if (echo.status.length > 0) params.status = echo.status.join(',');
    if (echo.assignee.length > 0) params.assignee = echo.assignee.join(',');
    if (echo.q) params.q = echo.q;
    if (echo.reported_from) params.reported_from = echo.reported_from;
    if (echo.reported_to) params.reported_to = echo.reported_to;
    if (echo.sort !== DEFAULT_SORT) params.sort = echo.sort;

    return params;
}

/** Query parameters for a filter state; empty selections never reach the URL. */
export function toQuery(state: TaskFilterState, statuses: string[]): Record<string, string> {
    const params: Record<string, string> = {};

    if (state.product.length > 0) params.product = state.product.join(',');
    const status = statusQuery(state.status, statuses);
    if (status) params.status = status;
    if (state.assignee.length > 0) params.assignee = state.assignee.join(',');
    if (state.q.trim()) params.q = state.q.trim();

    for (const field of DATE_FIELDS) {
        const range = state.dates[field.key];
        if (range?.from) params[`${field.key}_from`] = range.from;
        if (range?.to) params[`${field.key}_to`] = range.to;
    }

    if (state.sort !== DEFAULT_SORT) params.sort = state.sort;

    return params;
}

/**
 * The default selection already means "everything but DELETED", so it needs no param; the whole
 * list uses the server's `__all__` shortcut instead of 15 comma-separated codes.
 */
function statusQuery(selection: string[], statuses: string[]): string {
    if (selection.length === 0) return '';
    if (statuses.length > 0 && statuses.every((status) => selection.includes(status))) return ALL_STATUSES;
    if (sameSelection(selection, defaultStatusSelection(statuses))) return '';

    return selection.join(',');
}

/** Pills for product / module / type, shared by the list's Judul cell and the detail drawer. */
export const taskPillBase = 'inline-flex items-center px-1.5 py-0.5 rounded text-[10px] font-medium';
export const taskPillClass = {
    product: 'bg-zinc-100 text-zinc-700 dark:bg-zinc-800 dark:text-zinc-300',
    module: 'bg-indigo-50 text-indigo-700 dark:bg-indigo-900/30 dark:text-indigo-300',
    type: 'bg-purple-50 text-purple-700 dark:bg-purple-900/30 dark:text-purple-300',
} as const;

/** Colors of the action buttons, shared by the list's Aksi column and the detail drawer. */
export const taskActionClass = {
    take: 'border-sky-300 bg-sky-50 text-sky-700 hover:bg-sky-100 dark:border-sky-800 dark:bg-sky-950 dark:text-sky-300 dark:hover:bg-sky-900',
    takeover:
        'border-rose-300 bg-rose-50 text-rose-700 hover:bg-rose-100 dark:border-rose-800 dark:bg-rose-950 dark:text-rose-300 dark:hover:bg-rose-900',
    assign: 'border-indigo-300 bg-indigo-50 text-indigo-700 hover:bg-indigo-100 dark:border-indigo-800 dark:bg-indigo-950 dark:text-indigo-300 dark:hover:bg-indigo-900',
    devDone:
        'border-emerald-300 bg-emerald-50 text-emerald-700 hover:bg-emerald-100 dark:border-emerald-800 dark:bg-emerald-950 dark:text-emerald-300 dark:hover:bg-emerald-900',
    worklog:
        'border-amber-300 bg-amber-50 text-amber-700 hover:bg-amber-100 dark:border-amber-800 dark:bg-amber-950 dark:text-amber-300 dark:hover:bg-amber-900',
    plan: 'border-violet-300 bg-violet-50 text-violet-700 hover:bg-violet-100 dark:border-violet-800 dark:bg-violet-950 dark:text-violet-300 dark:hover:bg-violet-900',
} as const;
