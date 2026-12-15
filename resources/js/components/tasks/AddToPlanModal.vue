<script setup lang="ts">
import { ref, computed, onMounted, onUnmounted } from 'vue';
import { router } from '@inertiajs/vue3';

interface Props {
    taskExternalId: string;
    taskTitle: string;
    modelValue: boolean;
    onClose: () => void;
}

const props = defineProps<Props>();
const emit = defineEmits<{ (e: 'update:modelValue', value: boolean): void }>();

const form = ref({
    week: '',
    exec_date: '',
    priority: 'medium',
    employee_id: '',
});

const errors = ref<Record<string, string[]>>({});
const processing = ref(false);

// Default week: this week's Monday
const defaultWeek = computed(() => {
    const today = new Date();
    const day = today.getDay(); // 0 = Sunday
    const diff = today.getDate() - day + (day === 0 ? -6 : 1); // Monday
    const monday = new Date(today.setDate(diff));
    return monday.toISOString().split('T')[0];
});

// Default exec_date: tomorrow
const defaultExecDate = computed(() => {
    const tomorrow = new Date();
    tomorrow.setDate(tomorrow.getDate() + 1);
    return tomorrow.toISOString().split('T')[0];
});

function resetForm() {
    form.value.week = defaultWeek.value;
    form.value.exec_date = defaultExecDate.value;
    form.value.priority = 'medium';
    form.value.employee_id = '';
    errors.value = {};
}

function clearErrors() {
    errors.value = {};
}

async function submit() {
    if (processing.value) return;

    clearErrors();
    processing.value = true;

    const data = {
        week: form.value.week,
        exec_date: form.value.exec_date || undefined,
        priority: form.value.priority,
        employee_id: form.value.employee_id || undefined,
    };

    try {
        await router.post(`/plans/from-task/${encodeURIComponent(props.taskExternalId)}`, data, {
            preserveScroll: true,
            onSuccess: (page) => {
                const flash = page.props.flash as
                    | { success?: string; error?: string; existing_plan_id?: string }
                    | undefined;
                if (flash?.success) {
                    window.dispatchEvent(
                        new CustomEvent('toast', { detail: { message: flash.success, type: 'success' } }),
                    );
                } else if (flash?.error) {
                    window.dispatchEvent(new CustomEvent('toast', { detail: { message: flash.error, type: 'error' } }));
                    if (flash.existing_plan_id) {
                        window.dispatchEvent(
                            new CustomEvent('toast', {
                                detail: {
                                    message: `Lihat plan item #${flash.existing_plan_id}`,
                                    type: 'info',
                                    action: {
                                        label: 'Buka',
                                        onClick: () => router.visit(`/plans?week=${form.value.week}`),
                                    },
                                },
                            }),
                        );
                    }
                }
                close();
            },
            onError: (err: {
                response?: { status: number; data: { message?: string; plan_item_id?: number; week?: string } };
            }) => {
                // Validation errors (422) are handled by Inertia's errors prop
                // Non-422 errors (like 409) need special handling
                if (err.response?.status === 409) {
                    const body = err.response.data;
                    window.dispatchEvent(
                        new CustomEvent('toast', {
                            detail: {
                                message: body.message || 'Task sudah ada di plan minggu itu.',
                                type: 'error',
                                action: body.plan_item_id
                                    ? {
                                          label: 'Buka',
                                          onClick: () => router.visit(`/plans?week=${body.week}`),
                                      }
                                    : undefined,
                            },
                        }),
                    );
                }
            },
            onFinish: () => {
                processing.value = false;
            },
        });
    } catch {
        processing.value = false;
    }
}

function close() {
    emit('update:modelValue', false);
    props.onClose();
}

function handleKeydown(e: KeyboardEvent) {
    if (e.key === 'Escape') close();
}

onMounted(() => {
    resetForm();
    document.addEventListener('keydown', handleKeydown);
    document.body.style.overflow = 'hidden';
});

onUnmounted(() => {
    document.removeEventListener('keydown', handleKeydown);
    document.body.style.overflow = '';
});

const formatWeekLabel = (dateStr: string) => {
    const date = new Date(dateStr + 'T00:00:00');
    return date.toLocaleDateString('id-ID', { weekday: 'long', day: 'numeric', month: 'long', year: 'numeric' });
};
</script>

<template>
    <Transition appear>
        <div class="fixed inset-0 z-50 flex items-center justify-center bg-zinc-900/30" @click.self="close">
            <div class="w-full max-w-md mx-4 bg-white dark:bg-zinc-900 rounded-lg shadow-xl animate-slide-down">
                <div class="flex items-center justify-between px-4 py-3 border-b border-zinc-200 dark:border-zinc-800">
                    <h3 class="text-lg font-semibold text-zinc-900 dark:text-zinc-100">Tambah ke Plan</h3>
                    <button
                        type="button"
                        @click="close"
                        class="p-1 rounded text-zinc-500 hover:text-zinc-700 hover:bg-zinc-100 dark:hover:bg-zinc-800"
                    >
                        <svg class="h-5 w-5" fill="none" stroke="currentColor" viewBox="0 0 24 24">
                            <path
                                stroke-linecap="round"
                                stroke-linejoin="round"
                                stroke-width="2"
                                d="M6 18L18 6M6 6l12 12"
                            />
                        </svg>
                    </button>
                </div>

                <form @submit.prevent="submit" class="p-4 space-y-4">
                    <p class="text-sm text-zinc-600 dark:text-zinc-400">
                        Task: <span class="font-medium text-zinc-900 dark:text-zinc-100">{{ props.taskTitle }}</span>
                    </p>

                    <div>
                        <label class="block text-xs font-medium text-zinc-700 dark:text-zinc-300 mb-1">
                            Minggu rencana <span class="text-red-500">*</span>
                        </label>
                        <input
                            v-model="form.week"
                            type="date"
                            class="w-full rounded border border-zinc-300 bg-white px-3 py-2 text-sm text-zinc-900 dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-100 focus:outline-none focus:ring-2 focus:ring-indigo-500"
                            required
                        />
                        <p class="mt-1 text-xs text-zinc-500 dark:text-zinc-400">
                            Senin minggu ini: {{ formatWeekLabel(defaultWeek) }}
                        </p>
                        <p v-if="errors.week" class="mt-1 text-xs text-red-600 dark:text-red-400">
                            {{ errors.week[0] }}
                        </p>
                    </div>

                    <div>
                        <label class="block text-xs font-medium text-zinc-700 dark:text-zinc-300 mb-1">
                            Tanggal eksekusi
                        </label>
                        <input
                            v-model="form.exec_date"
                            type="date"
                            class="w-full rounded border border-zinc-300 bg-white px-3 py-2 text-sm text-zinc-900 dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-100 focus:outline-none focus:ring-2 focus:ring-indigo-500"
                        />
                        <p class="mt-1 text-xs text-zinc-500 dark:text-zinc-400">
                            Default: besok ({{ formatWeekLabel(defaultExecDate) }})
                        </p>
                        <p v-if="errors.exec_date" class="mt-1 text-xs text-red-600 dark:text-red-400">
                            {{ errors.exec_date[0] }}
                        </p>
                    </div>

                    <div>
                        <label class="block text-xs font-medium text-zinc-700 dark:text-zinc-300 mb-1">
                            Prioritas <span class="text-red-500">*</span>
                        </label>
                        <select
                            v-model="form.priority"
                            class="w-full rounded border border-zinc-300 bg-white px-3 py-2 text-sm text-zinc-900 dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-100 focus:outline-none focus:ring-2 focus:ring-indigo-500"
                            required
                        >
                            <option value="high">High</option>
                            <option value="medium">Medium</option>
                            <option value="low">Low</option>
                        </select>
                        <p v-if="errors.priority" class="mt-1 text-xs text-red-600 dark:text-red-400">
                            {{ errors.priority[0] }}
                        </p>
                    </div>

                    <!-- employee_id is hidden; leads can use it via separate UI if needed -->

                    <div class="flex justify-end gap-2 pt-2">
                        <button
                            type="button"
                            @click="close"
                            class="rounded-md border border-zinc-300 bg-white px-4 py-2 text-sm font-medium text-zinc-700 hover:bg-zinc-50 dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-300 dark:hover:bg-zinc-800"
                            :disabled="processing"
                        >
                            Batal
                        </button>
                        <button
                            type="submit"
                            class="rounded-md bg-zinc-900 px-4 py-2 text-sm font-medium text-white disabled:cursor-not-allowed disabled:opacity-50 dark:bg-zinc-100 dark:text-zinc-900"
                            :disabled="processing"
                        >
                            {{ processing ? 'Menyimpan…' : 'Tambahkan ke Plan' }}
                        </button>
                    </div>
                </form>
            </div>
        </div>
    </Transition>
</template>

<style scoped>
@keyframes slideDown {
    from {
        opacity: 0;
        transform: translateY(-10px);
    }
    to {
        opacity: 1;
        transform: translateY(0);
    }
}

.animate-slide-down {
    animation: slideDown 0.2s ease-out;
}
</style>
