<script setup lang="ts">
import { ref, reactive, computed, onUnmounted } from 'vue';
import { router, usePage } from '@inertiajs/vue3';

import BaseInput from '@/components/ui/BaseInput.vue';
import BaseButton from '@/components/ui/BaseButton.vue';
import BaseCheckbox from '@/components/ui/BaseCheckbox.vue';
import MarkdownText from '@/components/ui/MarkdownText.vue';

interface ProductOption {
    code: string;
    name: string;
}

interface ModuleOption {
    code: string;
    name: string;
}

interface ProposedTask {
    title: string;
    description: string;
    product_code: string;
    module_code: string;
    type_code: string;
    severity_code: string;
    priority_code: string;
    estimated_hours?: number | null;
    // Empty input means no Lead estimate.
    lead_estimate_hours?: number | string | null;
    assignee_user_id?: string | null;
}

interface GenerationStatus {
    id: number;
    status: string;
    approval_status: string | null;
    proposals: ProposedTask[] | null;
    approved_proposals: ProposedTask[] | null;
    items: Array<{
        index: number;
        status: string;
        task_id: string | null;
        error: string | null;
    }>;
    error: string | null;
    created_at: string;
    updated_at: string;
}

interface GenerateResponse {
    ok: boolean;
    proposals: ProposedTask[];
}

interface ApproveResponse {
    ok: boolean;
    generation_id: number;
    approved: number;
    queued: number;
}

interface AssigneeOption {
    id: string;
    name: string;
}

interface PageProps {
    products: ProductOption[];
    modulesByProduct: Record<string, ModuleOption[]>;
    assignees: AssigneeOption[];
    can_manage_estimates: boolean;
    can: {
        roles: string[];
    };
    success?: string;
    error?: string;
    [key: string]: unknown;
}

const props = defineProps<PageProps>();

const page = usePage<PageProps>();

const isLead = computed(() => page.props.can.roles.includes('lead'));

// --- Section 1: Input Form ---
const form = reactive({
    text: '',
    product_codes: [] as string[],
});

// Store the form data used for generation (needed for approve)
const lastGenerateForm = reactive({
    text: '',
    product_codes: [] as string[],
});

const errors = ref<Record<string, string>>({});
const generating = ref(false);
const generationId = ref<number | null>(null);

// --- Section 2: Polling Status ---
const status = ref<GenerationStatus | null>(null);
const polling = ref(false);
let pollTimer: ReturnType<typeof setInterval> | null = null;

const statusLabel = computed(() => {
    if (!status.value) return '';
    // Use approval_status if available (for post-approve states), otherwise use status
    const displayStatus = status.value.approval_status || status.value.status;
    switch (displayStatus) {
        case 'queued':
            return 'Menunggu antrian...';
        case 'running':
            return 'Memproses dengan AI...';
        case 'done':
            return status.value.proposals ? `Selesai - ${status.value.proposals.length} usulan` : 'Selesai';
        case 'pending_approval':
            return 'Menunggu persetujuan...';
        case 'approved':
            return 'Semua disetujui & dikirim ke TaskMgr';
        case 'partial':
            return 'Sebagian disetujui, sebagian gagal';
        case 'approval_failed':
            return 'Semua gagal dikirim ke TaskMgr';
        case 'failed':
            return `Gagal: ${status.value.error || 'Unknown error'}`;
        default:
            return displayStatus;
    }
});

const statusColor = computed(() => {
    if (!status.value) return '';
    const displayStatus = status.value.approval_status || status.value.status;
    switch (displayStatus) {
        case 'queued':
        case 'running':
            return 'bg-blue-50 text-blue-800 dark:bg-blue-900/30 dark:text-blue-400';
        case 'done':
        case 'approved':
            return 'bg-emerald-50 text-emerald-800 dark:bg-emerald-900/30 dark:text-emerald-400';
        case 'pending_approval':
            return 'bg-blue-50 text-blue-800 dark:bg-blue-900/30 dark:text-blue-400';
        case 'partial':
            return 'bg-amber-50 text-amber-800 dark:bg-amber-900/30 dark:text-amber-400';
        case 'approval_failed':
            return 'bg-red-50 text-red-800 dark:bg-red-900/30 dark:text-red-400';
        case 'failed':
            return 'bg-red-50 text-red-800 dark:bg-red-900/30 dark:text-red-400';
        default:
            return 'bg-zinc-50 text-zinc-800 dark:bg-zinc-800 dark:text-zinc-400';
    }
});

// --- Section 3: Proposals Table ---
function normalizeProposals(list: ProposedTask[]): ProposedTask[] {
    return list.map((p) => ({
        ...p,
        assignee_user_id: p.assignee_user_id ?? '',
        lead_estimate_hours: p.estimated_hours ? Math.round(p.estimated_hours * 100) / 100 : '',
    }));
}

const proposals = ref<ProposedTask[]>([]);
const editingIndex = ref<number | null>(null);
const selectedIndices = ref<Set<number>>(new Set());
const approving = ref(false);
const approveResults = ref<Record<number, { success: boolean; taskId?: string; error?: string }>>({});

const priorityOptions = [
    { value: 'URGENT', label: 'Urgent' },
    { value: 'HIGH', label: 'High' },
    { value: 'NORMAL', label: 'Normal' },
    { value: 'LOW', label: 'Low' },
];

const severityOptions = [
    { value: 'CRITICAL', label: 'Critical' },
    { value: 'HIGH', label: 'High' },
    { value: 'MEDIUM', label: 'Medium' },
    { value: 'LOW', label: 'Low' },
];

const typeOptions = [
    { value: 'FEATURE', label: 'Feature' },
    { value: 'BUG', label: 'Bug' },
    { value: 'IMPROVEMENT', label: 'Improvement' },
    { value: 'ANALYSIS', label: 'Analysis' },
    { value: 'SUBTASK', label: 'Subtask' },
];

function clearErrors() {
    errors.value = {};
}

function getModulesForProduct(productCode: string): ModuleOption[] {
    return props.modulesByProduct[productCode] || [];
}

async function handleGenerate() {
    clearErrors();
    generating.value = true;

    try {
        const response = await fetch('/api/ai-tasks', {
            method: 'POST',
            headers: {
                'Content-Type': 'application/json',
                Accept: 'application/json',
                'X-CSRF-TOKEN': document.querySelector('meta[name="csrf-token"]')?.getAttribute('content') || '',
            },
            body: JSON.stringify(form),
            credentials: 'same-origin',
        });

        const data: GenerateResponse = await response.json();

        if (data.ok && data.proposals) {
            // Store form data for approve call
            lastGenerateForm.text = form.text;
            lastGenerateForm.product_codes = [...form.product_codes];
            // Store proposals directly (sync generate returns proposals)
            proposals.value = normalizeProposals(data.proposals);
            // Select all by default
            selectedIndices.value = new Set(data.proposals.map((_, i) => i));
            // Fresh batch: drop the previous generation's status so its items
            // cannot grey out the new rows by index.
            stopPolling();
            generationId.value = null;
            status.value = null;
            approveResults.value = {};
        } else if (!response.ok) {
            const err = await response.json();
            if (err.errors) {
                errors.value = err.errors as unknown as Record<string, string>;
            }
        }
    } catch (e) {
        console.error('Generate failed:', e);
    } finally {
        generating.value = false;
    }
}

function startPolling(id: number) {
    polling.value = true;
    pollTimer = setInterval(() => {
        fetch(`/api/ai-generations/${id}`)
            .then((res) => res.json())
            .then((data: GenerationStatus) => {
                status.value = data;
                if (data.status === 'done' && data.proposals) {
                    proposals.value = normalizeProposals(data.proposals);
                    selectedIndices.value = new Set(data.proposals.map((_, i) => i));
                    approveResults.value = {};
                    stopPolling();
                } else if (data.status === 'failed') {
                    stopPolling();
                }
            })
            .catch(() => {
                // Ignore poll errors, will retry
            });
    }, 2000);
}

function stopPolling() {
    polling.value = false;
    if (pollTimer) {
        clearInterval(pollTimer);
        pollTimer = null;
    }
}

async function handleApprove() {
    // Only the ticked proposals become tasks.
    const chosen = proposals.value.filter((_, index) => selectedIndices.value.has(index));
    if (chosen.length === 0) return;

    approving.value = true;

    try {
        const response = await fetch('/api/ai-generations/approve', {
            method: 'POST',
            headers: {
                'Content-Type': 'application/json',
                Accept: 'application/json',
                'X-CSRF-TOKEN': document.querySelector('meta[name="csrf-token"]')?.getAttribute('content') || '',
            },
            body: JSON.stringify({
                text: lastGenerateForm.text,
                product_codes: lastGenerateForm.product_codes,
                edited_proposals: chosen.map((p) => ({
                    ...p,
                    assignee_user_id: p.assignee_user_id || null,
                    lead_estimate_hours: p.lead_estimate_hours === '' ? null : p.lead_estimate_hours,
                })),
            }),
            credentials: 'same-origin',
        });

        const data: ApproveResponse = await response.json();

        if (data.ok) {
            generationId.value = data.generation_id;
            // The server numbers results by position in what was sent, so show exactly that list.
            proposals.value = chosen;
            selectedIndices.value = new Set(chosen.map((_, index) => index));
            editingIndex.value = null;
            // Mark all as pending
            proposals.value.forEach((_, idx) => {
                approveResults.value[idx] = { success: true, taskId: 'Menunggu TaskMgr...' };
            });

            // Start polling the generation status to see when all are done
            pollApprovalStatus();
        } else if (!response.ok) {
            // The body was already read above.
            const err = data as unknown as { errors?: Record<string, string> };
            if (err.errors) {
                errors.value = err.errors;
            }
        }
    } catch (e) {
        console.error('Approve failed:', e);
    } finally {
        approving.value = false;
    }
}

function pollApprovalStatus() {
    if (!generationId.value) return;

    const checkTimer = setInterval(() => {
        fetch(`/api/ai-generations/${generationId.value}`)
            .then((res) => res.json())
            .then((data: GenerationStatus) => {
                status.value = data;
                // Check if approval is complete
                if (data.status === 'approved' || data.status === 'partial' || data.status === 'approval_failed') {
                    // Approval done - could show final results
                    clearInterval(checkTimer);
                    // Optionally show a toast/success message
                }
            })
            .catch(() => {});
    }, 3000);
}

function toggleSelectAll() {
    if (selectedIndices.value.size === proposals.value.length) {
        selectedIndices.value.clear();
    } else {
        selectedIndices.value = new Set(proposals.value.map((_, i) => i));
    }
}

function isSelected(index: number): boolean {
    return selectedIndices.value.has(index);
}

function toggleSelect(index: number) {
    if (selectedIndices.value.has(index)) {
        selectedIndices.value.delete(index);
    } else {
        selectedIndices.value.add(index);
    }
}

function startEdit(index: number) {
    editingIndex.value = index;
}

// Following a link inside the rendered description must not drop the user into edit mode.
function onDescriptionClick(event: MouseEvent, index: number) {
    if ((event.target as HTMLElement).closest('a')) return;
    startEdit(index);
}

function cancelEdit() {
    editingIndex.value = null;
}

function getApproveResult(index: number): { success: boolean; taskId?: string; error?: string } | null {
    return approveResults.value[index] || null;
}

function getItemStatus(index: number): { status: string; task_id: string | null; error: string | null } | null {
    if (!status.value?.items) return null;
    const item = status.value.items.find((i: any) => i.index === index);
    return item || null;
}

function isApproved(index: number): boolean {
    const item = getItemStatus(index);
    return item?.status === 'sent';
}

function isFailed(index: number): boolean {
    const item = getItemStatus(index);
    return item?.status === 'failed';
}

function isPending(index: number): boolean {
    const item = getItemStatus(index);
    return item?.status === 'queued';
}

function getStatusBadgeClass(status: string): string {
    switch (status) {
        case 'done':
            return 'bg-emerald-100 text-emerald-800 dark:bg-emerald-900/40 dark:text-emerald-300';
        case 'pending_approval':
            return 'bg-blue-100 text-blue-800 dark:bg-blue-900/40 dark:text-blue-300';
        case 'approved':
            return 'bg-emerald-100 text-emerald-800 dark:bg-emerald-900/40 dark:text-emerald-300';
        case 'partial':
            return 'bg-amber-100 text-amber-800 dark:bg-amber-900/40 dark:text-amber-300';
        case 'approval_failed':
            return 'bg-red-100 text-red-800 dark:bg-red-900/40 dark:text-red-300';
        case 'failed':
            return 'bg-red-100 text-red-800 dark:bg-red-900/40 dark:text-red-300';
        default:
            return 'bg-zinc-100 text-zinc-800 dark:bg-zinc-800 dark:text-zinc-300';
    }
}

onUnmounted(() => {
    stopPolling();
});
</script>

<template>
    <div class="flex flex-col gap-6 max-w-7xl mx-auto" v-if="isLead">
        <div class="flex flex-col sm:flex-row sm:items-center sm:justify-between gap-4">
            <div>
                <h1 class="text-2xl font-semibold text-zinc-900 dark:text-zinc-100">AI Task Builder</h1>
                <p class="text-sm text-zinc-500 dark:text-zinc-400">
                    Tulis deskripsi tugas, pilih produk kandidat, dan biarkan AI menghasilkan usulan task.
                </p>
            </div>
        </div>

        <!-- Flash Messages -->
        <div
            v-if="$page.props.success"
            class="rounded-lg bg-emerald-50 p-4 text-emerald-800 dark:bg-emerald-900/30 dark:text-emerald-400"
        >
            {{ $page.props.success }}
        </div>
        <div
            v-if="$page.props.error"
            class="rounded-lg bg-red-50 p-4 text-red-800 dark:bg-red-900/30 dark:text-red-400"
        >
            {{ $page.props.error }}
        </div>

        <!-- Section 1: Input Form -->
        <div class="rounded-lg border border-zinc-200 bg-white p-6 shadow-sm dark:border-zinc-800 dark:bg-zinc-900">
            <h2 class="text-lg font-medium text-zinc-900 dark:text-zinc-100 mb-6">1. Input Deskripsi & Produk</h2>

            <div class="space-y-4">
                <div>
                    <label class="block text-sm font-medium text-zinc-700 dark:text-zinc-300 mb-1">
                        Deskripsi Tugas (min 20, max 60000 karakter)
                    </label>
                    <textarea
                        v-model="form.text"
                        rows="4"
                        class="w-full rounded-md border border-zinc-300 bg-white px-3 py-2 text-sm text-zinc-900 placeholder:text-zinc-400 focus:outline-none focus:ring-2 focus:ring-indigo-500 focus:border-indigo-500 dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-100 dark:placeholder:text-zinc-500 disabled:cursor-not-allowed disabled:opacity-50"
                        :disabled="generating"
                        placeholder="Contoh: Buat fitur login dengan OAuth2, validasi email, dan redirect ke dashboard. Produk: CORE, AUTH. Modul: user, auth. Tipe: feature. Priority: high."
                    ></textarea>
                    <p v-if="errors.text" class="mt-1 text-sm text-red-600 dark:text-red-400">{{ errors.text }}</p>
                    <p class="mt-1 text-xs text-zinc-500 dark:text-zinc-400">{{ form.text.length }}/60000 karakter</p>
                </div>

                <div>
                    <label class="block text-sm font-medium text-zinc-700 dark:text-zinc-300 mb-1">
                        Produk Kandidat (kosongkan = semua produk aktif)
                    </label>
                    <div class="flex flex-wrap gap-2">
                        <label
                            v-for="product in products"
                            :key="product.code"
                            class="inline-flex items-center gap-1.5 rounded border border-zinc-300 px-3 py-1.5 text-sm cursor-pointer hover:bg-zinc-50 dark:border-zinc-700 dark:bg-zinc-900 dark:hover:bg-zinc-800"
                        >
                            <input
                                type="checkbox"
                                :value="product.code"
                                v-model="form.product_codes"
                                class="h-4 w-4 rounded border-zinc-300 text-indigo-600 focus:ring-indigo-500"
                            />
                            <span class="font-mono">{{ product.code }}</span>
                            <span class="text-zinc-500 dark:text-zinc-400">{{ product.name }}</span>
                        </label>
                    </div>
                    <p v-if="!products.length" class="mt-1 text-sm text-zinc-500 dark:text-zinc-400">
                        Belum ada produk aktif. Sinkronkan master produk di halaman Produk terlebih dahulu.
                    </p>
                </div>

                <div class="flex gap-3 pt-4 border-t border-zinc-200 dark:border-zinc-800">
                    <BaseButton
                        variant="primary"
                        @click="handleGenerate"
                        :disabled="generating || form.text.trim().length < 20"
                    >
                        {{ generating ? 'Menghasilkan…' : 'Generate' }}
                    </BaseButton>
                    <span v-if="generationId && !polling" class="flex items-center text-sm text-zinc-500">
                        Generation ID: {{ generationId }}
                    </span>
                </div>
            </div>
        </div>

        <!-- Section 2: Status Polling (shows after approve) -->
        <div v-if="generationId" class="rounded-lg border p-4" :class="statusColor">
            <div class="flex items-center gap-3">
                <div v-if="polling" class="flex items-center gap-2">
                    <svg class="animate-spin h-5 w-5" viewBox="0 0 24 24">
                        <circle
                            class="opacity-25"
                            cx="12"
                            cy="12"
                            r="10"
                            stroke="currentColor"
                            stroke-width="3"
                            fill="none"
                        ></circle>
                        <path
                            class="opacity-75"
                            fill="currentColor"
                            d="M4 12a8 8 0 018-8V0C5.373 0 0 5.373 0 12h4zm2 5.291A7.962 7.962 0 014 12H0c0 3.042 1.135 5.824 3 7.938l3-2.647z"
                        ></path>
                    </svg>
                    <span class="font-medium">{{ statusLabel }}</span>
                </div>
                <div v-else class="font-medium">{{ statusLabel }}</div>
            </div>
        </div>

        <!-- Section 2b: Generate complete, ready for approve -->
        <div
            v-else-if="proposals.length > 0 && !generationId"
            class="rounded-lg border border-emerald-200 bg-emerald-50 p-4 dark:border-emerald-900/30 dark:bg-emerald-900/20"
        >
            <div class="flex items-center gap-3">
                <svg
                    class="h-5 w-5 text-emerald-600 dark:text-emerald-400"
                    fill="none"
                    stroke="currentColor"
                    viewBox="0 0 24 24"
                >
                    <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M5 13l4 4L19 7" />
                </svg>
                <span class="font-medium text-emerald-800 dark:text-emerald-300">
                    Generate selesai - {{ proposals.length }} usulan siap untuk di-approve.
                </span>
            </div>
        </div>

        <!-- Section 3: Usulan Task -->
        <div
            v-if="proposals.length > 0"
            class="rounded-lg border border-zinc-200 bg-white shadow-sm dark:border-zinc-800 dark:bg-zinc-900"
        >
            <div class="border-b border-zinc-200 bg-zinc-50 px-4 py-3 dark:border-zinc-800 dark:bg-zinc-800">
                <div class="flex flex-col sm:flex-row sm:items-center sm:justify-between gap-3">
                    <h2 class="text-lg font-medium text-zinc-900 dark:text-zinc-100">
                        3. Usulan Task ({{ proposals.length }})
                    </h2>
                    <div class="flex items-center gap-3">
                        <label
                            class="flex items-center gap-1.5 text-sm text-zinc-700 dark:text-zinc-300 cursor-pointer"
                        >
                            <input
                                type="checkbox"
                                :checked="selectedIndices.size === proposals.length"
                                @change="toggleSelectAll"
                                class="h-4 w-4 rounded border-zinc-300 text-indigo-600 focus:ring-indigo-500"
                            />
                            Pilih semua
                        </label>
                        <BaseButton
                            variant="primary"
                            @click="handleApprove"
                            :disabled="approving || selectedIndices.size === 0"
                        >
                            {{ approving ? 'Mengajukan…' : `Approve & Create (${selectedIndices.size})` }}
                        </BaseButton>
                    </div>
                </div>
            </div>

            <ul class="divide-y divide-zinc-200 dark:divide-zinc-800">
                <li
                    v-for="(proposal, index) in proposals"
                    :key="index"
                    class="space-y-3 p-4"
                    :class="{ 'opacity-50': isApproved(index) }"
                >
                    <!-- Card header: checkbox, title, inline selects, status -->
                    <div class="flex flex-wrap items-start gap-2">
                        <input
                            type="checkbox"
                            :checked="isSelected(index)"
                            @change="toggleSelect(index)"
                            :disabled="isApproved(index) || approving"
                            class="mt-1 h-4 w-4 rounded border-zinc-300 text-indigo-600 focus:ring-indigo-500 disabled:opacity-50"
                        />

                        <div class="min-w-0 flex-1 basis-56">
                            <input
                                v-if="editingIndex === index"
                                v-model="proposal.title"
                                type="text"
                                class="w-full rounded border border-zinc-300 bg-white px-2 py-1 text-sm dark:border-zinc-700 dark:bg-zinc-800 font-medium"
                                @blur="cancelEdit"
                                @keyup.enter="cancelEdit"
                            />
                            <span
                                v-else
                                @click="startEdit(index)"
                                class="block cursor-pointer text-sm font-medium text-zinc-900 hover:underline dark:text-zinc-100"
                                >{{ proposal.title }}</span
                            >
                        </div>

                        <div class="flex flex-wrap items-center gap-2">
                            <select
                                v-model="proposal.priority_code"
                                class="rounded border border-zinc-300 bg-white px-2 py-1 text-sm dark:border-zinc-700 dark:bg-zinc-800"
                                :disabled="isApproved(index)"
                            >
                                <option v-for="opt in priorityOptions" :key="opt.value" :value="opt.value">
                                    {{ opt.label }}
                                </option>
                            </select>

                            <select
                                v-model="proposal.severity_code"
                                class="rounded border border-zinc-300 bg-white px-2 py-1 text-sm dark:border-zinc-700 dark:bg-zinc-800"
                                :disabled="isApproved(index)"
                            >
                                <option v-for="opt in severityOptions" :key="opt.value" :value="opt.value">
                                    {{ opt.label }}
                                </option>
                            </select>

                            <select
                                v-model="proposal.type_code"
                                class="rounded border border-zinc-300 bg-white px-2 py-1 text-sm dark:border-zinc-700 dark:bg-zinc-800"
                                :disabled="isApproved(index)"
                            >
                                <option v-for="opt in typeOptions" :key="opt.value" :value="opt.value">
                                    {{ opt.label }}
                                </option>
                            </select>
                        </div>

                        <div class="sm:ml-auto flex items-center">
                            <template v-if="isApproved(index)">
                                <div
                                    class="inline-flex items-center gap-1.5 text-xs text-emerald-600 dark:text-emerald-400"
                                >
                                    <svg class="h-4 w-4" fill="none" stroke="currentColor" viewBox="0 0 24 24">
                                        <path
                                            stroke-linecap="round"
                                            stroke-linejoin="round"
                                            stroke-width="2"
                                            d="M5 13l4 4L19 7"
                                        />
                                    </svg>
                                    <span>{{ getItemStatus(index)?.task_id || 'Dibuat' }}</span>
                                </div>
                            </template>
                            <template v-else-if="isFailed(index)">
                                <div class="inline-flex items-center gap-1.5 text-xs text-red-600 dark:text-red-400">
                                    <svg class="h-4 w-4" fill="none" stroke="currentColor" viewBox="0 0 24 24">
                                        <path
                                            stroke-linecap="round"
                                            stroke-linejoin="round"
                                            stroke-width="2"
                                            d="M6 18L18 6M6 6l12 12"
                                        />
                                    </svg>
                                    <span>{{ getItemStatus(index)?.error || 'Gagal' }}</span>
                                </div>
                            </template>
                            <template v-else-if="isPending(index)">
                                <span class="inline-flex items-center gap-1.5 text-xs text-blue-600 dark:text-blue-400">
                                    <svg class="animate-spin h-4 w-4" viewBox="0 0 24 24">
                                        <circle
                                            class="opacity-25"
                                            cx="12"
                                            cy="12"
                                            r="10"
                                            stroke="currentColor"
                                            stroke-width="3"
                                            fill="none"
                                        ></circle>
                                        <path
                                            class="opacity-75"
                                            fill="currentColor"
                                            d="M4 12a8 8 0 018-8V0C5.373 0 0 5.373 0 12h4zm2 5.291A7.962 7.962 0 014 12H0c0 3.042 1.135 5.824 3 7.938l3-2.647z"
                                        ></path>
                                    </svg>
                                    <span>Mengajukan…</span>
                                </span>
                            </template>
                            <span
                                v-else
                                class="inline-flex items-center px-2 py-0.5 rounded-full text-[11px] font-medium"
                                :class="
                                    status
                                        ? getStatusBadgeClass(status.approval_status || status.status)
                                        : 'bg-zinc-100 text-zinc-800 dark:bg-zinc-800 dark:text-zinc-300'
                                "
                            >
                                Menunggu approve
                            </span>
                        </div>
                    </div>

                    <!-- Produk & Modul -->
                    <div class="grid gap-2 sm:grid-cols-3">
                        <select
                            v-model="proposal.product_code"
                            class="w-full rounded border border-zinc-300 bg-white px-2 py-1 text-sm dark:border-zinc-700 dark:bg-zinc-800"
                            :disabled="isApproved(index)"
                            @change="proposal.module_code = ''"
                        >
                            <option v-for="product in products" :key="product.code" :value="product.code">
                                {{ product.code }} · {{ product.name }}
                            </option>
                        </select>

                        <div>
                            <div class="relative">
                                <input
                                    v-model="proposal.module_code"
                                    type="text"
                                    list="module-options"
                                    class="w-full rounded border border-zinc-300 bg-white px-2 py-1 text-sm dark:border-zinc-700 dark:bg-zinc-800"
                                    :disabled="isApproved(index)"
                                    placeholder="Ketik untuk cari..."
                                />
                                <datalist id="module-options">
                                    <option
                                        v-for="mod in getModulesForProduct(proposal.product_code)"
                                        :key="mod.code"
                                        :value="mod.code"
                                        :label="mod.name"
                                    ></option>
                                </datalist>
                            </div>
                            <p
                                v-if="
                                    proposal.module_code &&
                                    !getModulesForProduct(proposal.product_code).some(
                                        (m) => m.code === proposal.module_code,
                                    )
                                "
                                class="mt-1 text-xs text-red-600 dark:text-red-400"
                            >
                                Modul tidak valid untuk produk ini
                            </p>
                        </div>

                        <select
                            v-model="proposal.assignee_user_id"
                            class="w-full rounded border border-zinc-300 bg-white px-2 py-1 text-sm dark:border-zinc-700 dark:bg-zinc-800"
                            :disabled="isApproved(index)"
                        >
                            <option value="">Tanpa assignee</option>
                            <option v-for="assignee in assignees" :key="assignee.id" :value="assignee.id">
                                {{ assignee.name }}
                            </option>
                        </select>
                    </div>

                    <div v-if="can_manage_estimates" class="flex flex-wrap items-center gap-2 text-sm">
                        <label :for="`lead-estimate-${index}`" class="text-zinc-600 dark:text-zinc-400">
                            Estimasi Lead (jam)
                        </label>
                        <input
                            :id="`lead-estimate-${index}`"
                            v-model="proposal.lead_estimate_hours"
                            type="number"
                            min="0.01"
                            max="200"
                            step="0.01"
                            class="w-24 rounded border border-zinc-300 bg-white px-2 py-1 text-sm dark:border-zinc-700 dark:bg-zinc-800"
                            :disabled="isApproved(index)"
                        />
                        <span v-if="proposal.estimated_hours" class="text-xs text-zinc-500">
                            saran AI {{ proposal.estimated_hours }} jam
                        </span>
                        <span
                            v-if="errors[`edited_proposals.${index}.lead_estimate_hours`]"
                            class="text-xs text-red-600 dark:text-red-400"
                        >
                            {{ String(errors[`edited_proposals.${index}.lead_estimate_hours`]) }}
                        </span>
                    </div>

                    <!-- Deskripsi -->
                    <div>
                        <textarea
                            v-if="editingIndex === index"
                            v-model="proposal.description"
                            rows="8"
                            class="w-full rounded border border-zinc-300 bg-white px-2 py-1 font-mono text-xs dark:border-zinc-700 dark:bg-zinc-800"
                            @blur="cancelEdit"
                        ></textarea>
                        <div
                            v-else
                            title="Klik untuk mengedit (markdown)"
                            class="max-h-48 w-full cursor-text overflow-y-auto rounded border border-transparent px-2 py-1 text-sm text-zinc-700 hover:border-zinc-200 dark:text-zinc-300 dark:hover:border-zinc-700"
                            @click="onDescriptionClick($event, index)"
                        >
                            <MarkdownText :source="proposal.description" />
                        </div>
                    </div>
                </li>
            </ul>
        </div>

        <div
            v-if="!proposals.length && !generationId"
            class="rounded-lg border border-zinc-200 bg-zinc-50 p-6 text-center dark:border-zinc-800 dark:bg-zinc-900/50"
        >
            <p class="text-zinc-500 dark:text-zinc-400">Belum ada usulan. Klik Generate untuk memulai.</p>
        </div>
    </div>

    <div
        v-else
        class="rounded-lg border border-amber-200 bg-amber-50 p-6 text-center dark:border-amber-900/30 dark:bg-amber-900/20"
    >
        <svg class="mx-auto h-12 w-12 text-amber-500" fill="none" stroke="currentColor" viewBox="0 0 24 24">
            <path
                stroke-linecap="round"
                stroke-linejoin="round"
                stroke-width="2"
                d="M12 9v2m0 4h.01m-6.938 4h13.856c1.54 0 2.502-1.667 1.732-3L13.732 4c-.77-1.333-2.694-1.333-3.464 0L3.34 16c-.77 1.333.192 3 1.732 3z"
            />
        </svg>
        <h3 class="mt-2 text-lg font-medium text-amber-800 dark:text-amber-400">Akses Terbatas</h3>
        <p class="mt-1 text-sm text-amber-700 dark:text-amber-400">Hanya Lead yang dapat mengakses AI Task Builder.</p>
    </div>
</template>
