<script setup lang="ts">
import { router } from '@inertiajs/vue3';
import { reactive, ref } from 'vue';

interface RoleRow {
    id: number;
    name: string;
    permissions: string[];
}

const props = defineProps<{
    roles: RoleRow[];
    permissions: string[];
}>();

const saving = ref<string | null>(null);
const errors = reactive<Record<string, string[]>>({});

// Working copy of each role's checked permissions, seeded from the page props.
const draft = reactive<Record<string, string[]>>(
    Object.fromEntries(props.roles.map((role) => [role.name, [...role.permissions]])),
);

function isChecked(role: string, permission: string): boolean {
    return draft[role]?.includes(permission) ?? false;
}

function toggle(role: string, permission: string) {
    const list = draft[role] ?? [];
    draft[role] = list.includes(permission) ? list.filter((item) => item !== permission) : [...list, permission];
}

function save(role: RoleRow) {
    saving.value = role.name;
    for (const key of Object.keys(errors)) delete errors[key];
    router.put(
        `/roles/${role.name}`,
        { permissions: draft[role.name] ?? [] },
        {
            preserveScroll: true,
            onError: (bag) => {
                Object.assign(errors, bag);
            },
            onFinish: () => {
                saving.value = null;
            },
        },
    );
}

function isDirty(role: RoleRow): boolean {
    const current = [...role.permissions].sort().join(',');
    const next = [...(draft[role.name] ?? [])].sort().join(',');
    return current !== next;
}
</script>

<template>
    <div class="flex flex-col gap-6">
        <div class="flex flex-col gap-1">
            <h1 class="text-2xl font-semibold text-zinc-900 dark:text-zinc-100">Peran & Izin</h1>
            <p class="text-sm text-zinc-500 dark:text-zinc-400">
                Centang izin yang dimiliki tiap peran. Perubahan berlaku setelah disimpan dan mengganti izin peran
                tersebut.
            </p>
        </div>

        <div
            v-if="errors.permissions?.length"
            class="rounded-xl border border-red-200 bg-red-50 px-3 py-2 text-sm text-red-700 dark:border-red-900 dark:bg-red-950 dark:text-red-300"
        >
            {{ errors.permissions[0] }}
        </div>

        <div v-for="role in roles" :key="role.id" class="ui-card overflow-hidden">
            <div class="flex items-center justify-between gap-4 px-4 pt-5 pb-1">
                <h2 class="text-base font-semibold text-zinc-900 capitalize dark:text-zinc-100">{{ role.name }}</h2>
                <button
                    type="button"
                    :disabled="saving === role.name || !isDirty(role)"
                    class="ui-btn ui-btn-primary"
                    @click="save(role)"
                >
                    {{ saving === role.name ? 'Menyimpan…' : 'Simpan' }}
                </button>
            </div>

            <ul class="grid grid-cols-1 gap-2 px-4 py-3 sm:grid-cols-2 lg:grid-cols-3">
                <li v-for="permission in permissions" :key="permission" class="flex items-center gap-2 text-sm">
                    <input
                        :id="`${role.name}-${permission}`"
                        type="checkbox"
                        :checked="isChecked(role.name, permission)"
                        class="h-4 w-4 rounded border-zinc-300 text-indigo-600 focus:ring-indigo-500 dark:border-zinc-700 dark:bg-zinc-800"
                        @change="toggle(role.name, permission)"
                    />
                    <label :for="`${role.name}-${permission}`" class="font-mono text-zinc-700 dark:text-zinc-300">
                        {{ permission }}
                    </label>
                </li>
            </ul>
        </div>
    </div>
</template>
