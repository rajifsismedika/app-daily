/** One support capture as the server serializes it (see `handlers/supports.rs`). */
export interface SupportRow {
    id: number;
    employee_id: number;
    employee_name: string;
    product_code: string;
    product_name: string | null;
    module_code: string | null;
    problem: string;
    source: string;
    hours: string;
    work_date: string;
    status: string;
    last_error: string | null;
    plan_item_id: number | null;
    task_external_id: string | null;
    task_title: string | null;
    published_at: string | null;
    reported_by: string | null;
    existing_task_id: string | null;
}

export interface SupportDetail {
    can_edit: boolean;
    capture: SupportRow;
    plan_item: PlanItemRow | null;
    worklog: WorklogRow | null;
    status_history: OutboxRow[];
}

export interface PlanItemRow {
    id: number;
    title: string;
    exec_date: string | null;
    priority: string;
    status: string;
    is_adhoc: boolean;
}

export interface WorklogRow {
    id: number;
    work_date: string;
    hours: string;
    description: string;
    status: string;
    attempts: number;
    last_error: string | null;
    sent_at: string | null;
}

export interface OutboxRow {
    id: number;
    event_type: string;
    status: string;
    attempts: number;
    last_error: string | null;
    next_attempt_at: string | null;
    sent_at: string | null;
    created_at: string;
}

export interface EmployeeOption {
    id: number;
    name: string;
}

export interface ProductOption {
    code: string;
    name: string;
}

interface StatusStyle {
    label: string;
    badge: string;
}

const STATUS_STYLES: Record<string, StatusStyle> = {
    draft: {
        label: 'Draft',
        badge: 'bg-zinc-100 text-zinc-700 dark:bg-zinc-800 dark:text-zinc-300',
    },
    queued: {
        label: 'Menunggu TaskMgr',
        badge: 'bg-amber-100 text-amber-800 dark:bg-amber-900/30 dark:text-amber-300',
    },
    published: {
        label: 'Dipublikasikan',
        badge: 'bg-emerald-100 text-emerald-800 dark:bg-emerald-900/30 dark:text-emerald-300',
    },
    failed: {
        label: 'Gagal',
        badge: 'bg-red-100 text-red-800 dark:bg-red-900/30 dark:text-red-300',
    },
};

const SOURCE_LABELS: Record<string, string> = {
    chat_group: 'Chat Group',
    pm: 'PM',
    qa: 'QA',
    client: 'Client',
};

export function supportStatusLabel(status: string): string {
    return STATUS_STYLES[status]?.label ?? status;
}

export function supportStatusClass(status: string): string {
    return STATUS_STYLES[status]?.badge ?? 'bg-zinc-100 text-zinc-700 dark:bg-zinc-800 dark:text-zinc-300';
}

export function sourceLabel(source: string): string {
    return SOURCE_LABELS[source] ?? source;
}

/** A support date input defaults to the browser's local day, not UTC. */
export function todayIso(): string {
    const now = new Date();
    const month = String(now.getMonth() + 1).padStart(2, '0');
    const day = String(now.getDate()).padStart(2, '0');

    return `${now.getFullYear()}-${month}-${day}`;
}
