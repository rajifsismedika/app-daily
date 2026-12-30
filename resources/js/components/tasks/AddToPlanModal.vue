<script setup lang="ts">
import { ref, computed, onMounted } from 'vue';
import { router } from '@inertiajs/vue3';
import DateInput from '@/components/ui/DateInput.vue';
import SelectMenu from '@/components/ui/SelectMenu.vue';
import BaseDialog from '@/components/ui/BaseDialog.vue';
import FormField from '@/components/ui/FormField.vue';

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

// Default exec_date: empty (developer isi kapan mau kerjakan)
const defaultExecDate = computed(() => {
    return '';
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

onMounted(resetForm);

const formatWeekLabel = (dateStr: string) => {
    const date = new Date(dateStr + 'T00:00:00');
    return date.toLocaleDateString('id-ID', { weekday: 'long', day: 'numeric', month: 'long', year: 'numeric' });
};

const priorityOptions = [
    { value: 'high', label: 'High' },
    { value: 'medium', label: 'Medium' },
    { value: 'low', label: 'Low' },
];
</script>

<template>
    <BaseDialog open title="Tambah ke Plan" @close="close">
        <form @submit.prevent="submit" class="space-y-4">
            <p class="text-sm text-zinc-600 dark:text-zinc-400">
                Task: <span class="font-medium text-zinc-900 dark:text-zinc-100">{{ props.taskTitle }}</span>
            </p>

            <FormField
                label="Minggu rencana"
                required
                :hint="`Senin minggu ini: ${formatWeekLabel(defaultWeek)}`"
                :error="errors.week"
            >
                <DateInput v-model="form.week" required />
            </FormField>

            <FormField
                label="Tanggal eksekusi"
                hint="Opsional — isi kapan developer mau kerjakan (kosong = belum tentu)"
                :error="errors.exec_date"
            >
                <DateInput v-model="form.exec_date" />
            </FormField>

            <FormField label="Prioritas" required :error="errors.priority">
                <SelectMenu v-model="form.priority" required :options="priorityOptions" />
            </FormField>

            <!-- employee_id is hidden; leads can use it via separate UI if needed -->

            <div class="flex justify-end gap-2 pt-2">
                <button type="button" @click="close" class="ui-btn ui-btn-secondary" :disabled="processing">
                    Batal
                </button>
                <button type="submit" class="ui-btn ui-btn-primary" :disabled="processing">
                    {{ processing ? 'Menyimpan…' : 'Tambahkan ke Plan' }}
                </button>
            </div>
        </form>
    </BaseDialog>
</template>
