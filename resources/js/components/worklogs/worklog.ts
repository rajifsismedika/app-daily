/** One worklog entry as the server serializes it (see `handlers/worklogs.rs`). */
export interface WorklogEntryRow {
    id: number;
    employee_id: number;
    employee_name?: string;
    work_date: string;
    hours: string;
    description: string;
    status: string;
    attempts: number;
    last_error: string | null;
    sent_at: string | null;
    resolved_at: string | null;
    task_external_id: string | null;
    task_title: string | null;
}

interface StatusStyle {
    label: string;
    badge: string;
}

const STATUS_STYLES: Record<string, StatusStyle> = {
    queued: {
        label: 'Menunggu TaskMgr',
        badge: 'bg-amber-100 text-amber-800 dark:bg-amber-900/30 dark:text-amber-300',
    },
    sending: {
        label: 'Mengirim',
        badge: 'bg-blue-100 text-blue-800 dark:bg-blue-900/30 dark:text-blue-300',
    },
    sent: {
        label: 'Terkirim',
        badge: 'bg-emerald-100 text-emerald-800 dark:bg-emerald-900/30 dark:text-emerald-300',
    },
    needs_check: {
        label: 'Perlu dicek',
        badge: 'bg-red-100 text-red-800 dark:bg-red-900/30 dark:text-red-300',
    },
    already_exists: {
        label: 'Sudah ada di TaskMgr',
        badge: 'bg-zinc-200 text-zinc-700 dark:bg-zinc-700 dark:text-zinc-300',
    },
    cancelled: {
        label: 'Dibatalkan',
        badge: 'bg-zinc-100 text-zinc-600 dark:bg-zinc-800 dark:text-zinc-400',
    },
};

export function worklogStatusLabel(status: string): string {
    return STATUS_STYLES[status]?.label ?? status;
}

export function worklogStatusClass(status: string): string {
    return STATUS_STYLES[status]?.badge ?? 'bg-zinc-100 text-zinc-700 dark:bg-zinc-800 dark:text-zinc-300';
}

/** Entries that cannot move without a human decision: only these offer "Sudah ada" / "Kirim ulang". */
export function needsDecision(status: string): boolean {
    return status === 'needs_check';
}

export function canResend(status: string): boolean {
    return status === 'needs_check' || status === 'queued';
}

/** A worklog date input defaults to the browser's local day, not UTC. */
export function todayIso(): string {
    const now = new Date();
    const month = String(now.getMonth() + 1).padStart(2, '0');
    const day = String(now.getDate()).padStart(2, '0');

    return `${now.getFullYear()}-${month}-${day}`;
}

export function hoursText(hours: string): string {
    return `${Number(hours)} jam`;
}
