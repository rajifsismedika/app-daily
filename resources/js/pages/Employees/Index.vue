<script setup lang="ts">
import { router, usePage } from '@inertiajs/vue3';
import { reactive, ref, computed } from 'vue';

import BaseTable from '@/components/ui/BaseTable.vue';

interface Employee {
    id: number;
    name: string;
    level: string;
    role: string | null;
    joined_at: string | null;
    left_at: string | null;
    taskmgr_username: string | null;
    watching: boolean;
}

defineProps<{
    employees: Employee[];
    team_size: number;
}>();

const page = usePage();
const viewerId = computed(() => page.props.auth?.id);

const canManageEmployees = computed(() => page.props.can.permissions.includes('employees.manage'));

const levelOptions = ['junior', 'senior', 'lead'];
const roleOptions = [
    { value: 'anggota', label: 'Anggota' },
    { value: 'lead', label: 'Lead' },
];

const editing = ref<number | null>(null);
const errors = reactive<Record<string, string[]>>({});
const form = reactive({
    level: 'senior',
    role: 'anggota',
    joined_at: '',
    left_at: '',
});

const pullingMaster = ref(false);

async function pullMaster() {
    if (!canManageEmployees.value) return;
    pullingMaster.value = true;
    try {
        await router.post(
            '/employees/pull-master',
            {},
            {
                preserveScroll: true,
                onSuccess: () => {
                    router.reload();
                },
            },
        );
    } finally {
        pullingMaster.value = false;
    }
}

function startEdit(employee: Employee) {
    editing.value = employee.id;
    form.level = employee.level;
    form.role = employee.role ?? 'anggota';
    form.joined_at = employee.joined_at ?? '';
    form.left_at = employee.left_at ?? '';
    for (const key of Object.keys(errors)) delete errors[key];
}

function cancelEdit() {
    editing.value = null;
}

function save(employee: Employee) {
    router.put(
        `/employees/${employee.id}`,
        { ...form },
        {
            preserveScroll: true,
            onSuccess: () => {
                if (Object.keys(errors).length === 0) editing.value = null;
            },
            onError: (bag) => {
                for (const key of Object.keys(errors)) delete errors[key];
                Object.assign(errors, bag);
            },
        },
    );
}

function toggleWatch(employee: Employee) {
    const url = `/employees/${employee.id}/watch`;
    const options = { preserveScroll: true };
    if (employee.watching) router.delete(url, options);
    else router.post(url, {}, options);
}

function roleLabel(role: string | null): string {
    return roleOptions.find((option) => option.value === role)?.label ?? '—';
}

function isActive(employee: Employee): boolean {
    return !employee.left_at || employee.left_at > new Date().toISOString().slice(0, 10);
}
</script>

<template>
    <div class="flex flex-col gap-6">
        <div class="flex flex-col sm:flex-row sm:items-center sm:justify-between gap-4">
            <h1 class="text-2xl font-semibold text-zinc-900 dark:text-zinc-100">Karyawan</h1>
            <div v-if="canManageEmployees" class="flex gap-2">
                <button
                    type="button"
                    :disabled="pullingMaster"
                    @click="pullMaster"
                    class="inline-flex items-center justify-center rounded-md bg-indigo-600 px-3 py-2 text-sm font-semibold text-white shadow-sm hover:bg-indigo-500 focus-visible:outline focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-indigo-600 disabled:pointer-events-none disabled:opacity-50"
                >
                    {{ pullingMaster ? 'Mengambil…' : 'Tarik daftar karyawan dari TaskMgr' }}
                </button>
            </div>
        </div>

        <p class="text-sm text-zinc-500 dark:text-zinc-400">
            Memantau {{ team_size }} dari {{ employees.length }} karyawan
        </p>

        <div
            class="overflow-hidden rounded-lg border border-zinc-200 bg-white shadow-sm dark:border-zinc-800 dark:bg-zinc-900"
        >
            <BaseTable>
                <thead
                    class="bg-zinc-50 text-left text-xs font-medium tracking-wider text-zinc-500 uppercase dark:bg-zinc-800"
                >
                    <tr>
                        <th class="px-4 py-3">Nama</th>
                        <th class="px-4 py-3">Level</th>
                        <th class="px-4 py-3">Peran</th>
                        <th class="px-4 py-3">Masuk</th>
                        <th class="px-4 py-3">Keluar</th>
                        <th class="px-4 py-3">Status</th>
                        <th class="px-4 py-3">TaskMgr</th>
                        <th class="px-4 py-3">Pantau</th>
                        <th class="px-4 py-3"></th>
                    </tr>
                </thead>
                <tbody class="divide-y divide-zinc-200 dark:divide-zinc-800">
                    <tr
                        v-for="employee in employees"
                        :key="employee.id"
                        class="hover:bg-zinc-50 dark:hover:bg-zinc-800/50"
                    >
                        <td class="px-4 py-3 text-zinc-900 dark:text-zinc-100">
                            {{ employee.name
                            }}<span v-if="employee.id === viewerId" class="ml-1 text-xs text-zinc-500">(Anda)</span>
                        </td>
                        <td class="px-4 py-3">
                            <select
                                v-if="editing === employee.id"
                                v-model="form.level"
                                class="rounded border border-zinc-300 px-2 py-1 text-sm dark:border-zinc-700 dark:bg-zinc-800"
                            >
                                <option v-for="level in levelOptions" :key="level" :value="level">{{ level }}</option>
                            </select>
                            <span v-else class="text-zinc-900 dark:text-zinc-100">{{ employee.level }}</span>
                        </td>
                        <td class="px-4 py-3">
                            <select
                                v-if="editing === employee.id"
                                v-model="form.role"
                                class="rounded border border-zinc-300 px-2 py-1 text-sm dark:border-zinc-700 dark:bg-zinc-800"
                            >
                                <option v-for="role in roleOptions" :key="role.value" :value="role.value">
                                    {{ role.label }}
                                </option>
                            </select>
                            <span
                                v-else
                                :class="
                                    employee.role === 'lead'
                                        ? 'font-medium text-indigo-600 dark:text-indigo-400'
                                        : 'text-zinc-900 dark:text-zinc-100'
                                "
                            >
                                {{ roleLabel(employee.role) }}
                            </span>
                        </td>
                        <td class="px-4 py-3">
                            <input
                                v-if="editing === employee.id"
                                v-model="form.joined_at"
                                type="date"
                                class="rounded border border-zinc-300 px-2 py-1 text-sm dark:border-zinc-700 dark:bg-zinc-800"
                            />
                            <span v-else class="text-zinc-500">{{ employee.joined_at ?? '—' }}</span>
                        </td>
                        <td class="px-4 py-3">
                            <input
                                v-if="editing === employee.id"
                                v-model="form.left_at"
                                type="date"
                                class="rounded border border-zinc-300 px-2 py-1 text-sm dark:border-zinc-700 dark:bg-zinc-800"
                            />
                            <span v-else class="text-zinc-500">{{ employee.left_at ?? '—' }}</span>
                        </td>
                        <td class="px-4 py-3">
                            <span
                                v-if="isActive(employee)"
                                class="inline-flex items-center rounded-full bg-emerald-100 px-2.5 py-0.5 text-xs font-medium text-emerald-800 dark:bg-emerald-900 dark:text-emerald-300"
                            >
                                Aktif
                            </span>
                            <span
                                v-else
                                class="inline-flex items-center rounded-full bg-zinc-100 px-2.5 py-0.5 text-xs font-medium text-zinc-700 dark:bg-zinc-800 dark:text-zinc-300"
                            >
                                Nonaktif
                            </span>
                        </td>
                        <td class="px-4 py-3 text-zinc-500">{{ employee.taskmgr_username ?? '—' }}</td>
                        <td class="px-4 py-3">
                            <input
                                type="checkbox"
                                :checked="employee.watching"
                                :aria-label="`Pantau ${employee.name}`"
                                class="h-4 w-4 rounded border-zinc-300 text-indigo-600 focus:ring-indigo-500 dark:border-zinc-700 dark:bg-zinc-800"
                                @change="toggleWatch(employee)"
                            />
                        </td>
                        <td class="px-4 py-3 text-right">
                            <template v-if="editing === employee.id">
                                <button
                                    type="button"
                                    class="mr-3 font-medium text-emerald-600 hover:text-emerald-900"
                                    @click="save(employee)"
                                >
                                    Simpan
                                </button>
                                <button type="button" class="text-zinc-500 hover:text-zinc-900" @click="cancelEdit">
                                    Batal
                                </button>
                            </template>
                            <button
                                v-else
                                type="button"
                                class="font-medium text-indigo-600 hover:text-indigo-900"
                                @click="startEdit(employee)"
                            >
                                Ubah
                            </button>
                        </td>
                    </tr>
                </tbody>
            </BaseTable>

            <p v-if="employees.length === 0" class="px-4 py-8 text-center text-zinc-500">Belum ada karyawan.</p>
        </div>

        <p v-for="(messages, field) in errors" :key="field" class="text-sm text-red-600 dark:text-red-400">
            {{ messages[0] }}
        </p>
    </div>
</template>
