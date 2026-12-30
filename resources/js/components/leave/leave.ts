export const STATUS_LABELS: Record<string, string> = {
    draft: 'Draf',
    confirmed: 'Terkonfirmasi',
    sending: 'Mengirim',
    pending_signature: 'Menunggu tanda tangan',
    completed: 'Selesai',
    declined: 'Ditolak',
    cancelled: 'Dibatalkan',
    failed: 'Gagal kirim',
};

const STATUS_CLASSES: Record<string, string> = {
    draft: 'bg-zinc-100 text-zinc-700 dark:bg-zinc-800 dark:text-zinc-300',
    confirmed: 'bg-indigo-100 text-indigo-800 dark:bg-indigo-900/40 dark:text-indigo-300',
    sending: 'bg-blue-100 text-blue-800 dark:bg-blue-900/40 dark:text-blue-300',
    pending_signature: 'bg-amber-100 text-amber-800 dark:bg-amber-900/40 dark:text-amber-300',
    completed: 'bg-emerald-100 text-emerald-800 dark:bg-emerald-900/40 dark:text-emerald-300',
    declined: 'bg-red-100 text-red-800 dark:bg-red-900/40 dark:text-red-300',
    cancelled: 'bg-zinc-100 text-zinc-500 dark:bg-zinc-800 dark:text-zinc-400',
    failed: 'bg-red-100 text-red-800 dark:bg-red-900/40 dark:text-red-300',
};

export function statusBadgeClass(status: string): string {
    return `inline-flex items-center rounded-full px-2 py-0.5 text-[11px] font-medium ${STATUS_CLASSES[status] ?? STATUS_CLASSES.draft}`;
}

export interface HandoverTask {
    id?: number;
    description: string;
    due_date: string;
}

export interface LeaveDetail {
    id: number;
    employee_name: string;
    supervisor_name: string;
    supervisor_email: string;
    replacement_name: string;
    replacement_email: string;
    replacement_department_code: string;
    replacement_position_code: string;
    office_location: string;
    document_path: string | null;
    last_error: string | null;
    leave_type: string;
    leave_type_label: string;
    leave_type_other: string | null;
    start_date: string;
    end_date: string;
    total_days: number;
    return_date: string;
    notes: string;
    destination: string;
    leave_phone: string;
    status: string;
    handover_tasks: HandoverTask[];
}

/** `2026-12-21` -> `21/12/2026` */
export function formatDate(iso: string): string {
    const m = /^(\d{4})-(\d{2})-(\d{2})/.exec(iso);
    return m ? `${m[3]}/${m[2]}/${m[1]}` : iso;
}

const MONTHS = ['Jan', 'Feb', 'Mar', 'Apr', 'Mei', 'Jun', 'Jul', 'Agu', 'Sep', 'Okt', 'Nov', 'Des'];

/** `30 Des 2026 – 4 Jan 2027`, leaving out a month or year the two dates share. */
export function formatRange(start: string, end: string): string {
    const [y1, m1, d1] = start.slice(0, 10).split('-').map(Number);
    const [y2, m2, d2] = end.slice(0, 10).split('-').map(Number);
    const last = `${d2} ${MONTHS[m2 - 1]} ${y2}`;
    if (start.slice(0, 10) === end.slice(0, 10)) return last;
    if (y1 !== y2) return `${d1} ${MONTHS[m1 - 1]} ${y1} – ${last}`;
    return m1 === m2 ? `${d1} – ${last}` : `${d1} ${MONTHS[m1 - 1]} – ${last}`;
}

/** First letters of the first and last word. */
export function initials(name: string): string {
    const words = name.trim().split(/\s+/).filter(Boolean);
    const last = words.length > 1 ? words[words.length - 1][0] : '';
    return `${words[0]?.[0] ?? '?'}${last}`.toUpperCase();
}
