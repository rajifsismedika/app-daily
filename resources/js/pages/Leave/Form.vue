<script setup lang="ts">
import { Link, router } from '@inertiajs/vue3';
import { computed, reactive, ref } from 'vue';

import DateInput from '@/components/ui/DateInput.vue';
import type { HandoverTask, LeaveDetail } from '@/components/leave/leave';

interface Option {
    code: string;
    label: string;
}

interface Profile {
    full_name: string;
    gender: string;
    nip: string;
    birth_place: string;
    birth_date: string;
    address: string;
    phone: string;
    office_phone: string | null;
    office_email: string;
    department_code: string;
    position_code: string;
    supervisor_name: string;
    supervisor_email: string;
}

const props = defineProps<{
    leave: LeaveDetail | null;
    profile: Profile | null;
    supervisor: { name: string; email: string } | null;
    leave_types: Option[];
    departments: Option[];
    positions: Option[];
    office_locations: Option[];
    genders: string[];
    default_name: string;
    default_email: string;
}>();

const MAX_ROWS = 10;
const inputClass =
    'w-full rounded-md border border-zinc-300 bg-white px-3 py-2 text-sm text-zinc-900 focus:outline-none focus:ring-2 focus:ring-indigo-500 dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-100 disabled:opacity-50';
const card = 'rounded-lg border border-zinc-200 bg-white p-4 shadow-sm dark:border-zinc-800 dark:bg-zinc-900';
const label = 'mb-1 block text-xs font-medium text-zinc-600 dark:text-zinc-400';
const subheading = 'mb-3 text-xs font-semibold uppercase tracking-wide text-indigo-600 dark:text-indigo-400';
const btnPrimary =
    'rounded-md bg-indigo-600 px-3 py-2 text-sm font-semibold text-white shadow-sm hover:bg-indigo-500 disabled:pointer-events-none disabled:opacity-50';
const btnSecondary =
    'rounded-md border border-zinc-300 px-3 py-2 text-sm font-medium text-zinc-700 hover:bg-zinc-50 dark:border-zinc-700 dark:text-zinc-300 dark:hover:bg-zinc-800';

const genderLabels: Record<string, string> = { male: 'Laki-laki', female: 'Perempuan' };

// ---- profile (reusable) ----
const profileOpen = ref(!props.profile);
const profileForm = reactive({
    full_name: props.profile?.full_name ?? props.default_name,
    gender: props.profile?.gender ?? '',
    nip: props.profile?.nip ?? '',
    birth_place: props.profile?.birth_place ?? '',
    birth_date: props.profile?.birth_date ?? '',
    address: props.profile?.address ?? '',
    phone: props.profile?.phone ?? '',
    office_phone: props.profile?.office_phone ?? '',
    office_email: props.profile?.office_email ?? props.default_email,
    department_code: props.profile?.department_code ?? '',
    position_code: props.profile?.position_code ?? '',
});
const profileErrors = reactive<Record<string, string>>({});
const profileSaving = ref(false);

function optionLabel(options: Option[], code: string): string {
    return options.find((o) => o.code === code)?.label ?? code;
}

function saveProfile() {
    if (profileSaving.value) return;
    router.put(
        '/leave/profile',
        { ...profileForm },
        {
            preserveScroll: true,
            preserveState: true,
            onStart: () => {
                profileSaving.value = true;
                for (const k of Object.keys(profileErrors)) delete profileErrors[k];
            },
            onFinish: () => (profileSaving.value = false),
            onSuccess: () => (profileOpen.value = false),
            onError: (bag) => Object.assign(profileErrors, bag),
        },
    );
}

// ---- leave request ----
const form = reactive({
    leave_type: props.leave?.leave_type ?? 'annual',
    leave_type_other: props.leave?.leave_type_other ?? '',
    start_date: props.leave?.start_date ?? '',
    end_date: props.leave?.end_date ?? '',
    return_date: props.leave?.return_date ?? '',
    replacement_name: props.leave?.replacement_name ?? '',
    replacement_email: props.leave?.replacement_email ?? '',
    replacement_department_code: props.leave?.replacement_department_code ?? '',
    replacement_position_code: props.leave?.replacement_position_code ?? '',
    office_location: props.leave?.office_location ?? 'head_office',
    // Draft value, else the saved supervisor, else the team Lead.
    supervisor_name: props.leave?.supervisor_name ?? (props.profile?.supervisor_name || props.supervisor?.name || ''),
    supervisor_email:
        props.leave?.supervisor_email ?? (props.profile?.supervisor_email || props.supervisor?.email || ''),
    notes: props.leave?.notes ?? '',
    destination: props.leave?.destination ?? '',
});
const returnTouched = ref(!!props.leave);
const handover = ref<HandoverTask[]>(
    props.leave?.handover_tasks.map((t) => ({ description: t.description, due_date: t.due_date })) ?? [
        { description: '', due_date: '' },
    ],
);
const errors = reactive<Record<string, string>>({});
const saving = ref(false);

// Input terbuka hanya bila kosong; setelah disimpan ringkas, "Ubah" membukanya lagi.
const supervisorOpen = ref(!form.supervisor_name || !form.supervisor_email);
const supervisorEditing = computed(() => supervisorOpen.value || !!errors.supervisor_name || !!errors.supervisor_email);

const supervisorSaving = ref(false);
let supervisorBefore = { name: form.supervisor_name, email: form.supervisor_email };

function editSupervisor() {
    supervisorBefore = { name: form.supervisor_name, email: form.supervisor_email };
    supervisorOpen.value = true;
}

function closeSupervisor() {
    delete errors.supervisor_name;
    delete errors.supervisor_email;
    supervisorOpen.value = false;
}

function cancelSupervisor() {
    form.supervisor_name = supervisorBefore.name;
    form.supervisor_email = supervisorBefore.email;
    closeSupervisor();
}

const supervisorVisit = {
    preserveScroll: true,
    preserveState: true,
    onStart: () => {
        supervisorSaving.value = true;
        delete errors.supervisor_name;
        delete errors.supervisor_email;
    },
    onFinish: () => (supervisorSaving.value = false),
    onError: (bag: Record<string, string>) => Object.assign(errors, bag),
};

function saveSupervisor() {
    router.put(
        '/leave/profile/supervisor',
        { supervisor_name: form.supervisor_name, supervisor_email: form.supervisor_email },
        { ...supervisorVisit, onSuccess: closeSupervisor },
    );
}

function parse(date: string): Date | null {
    return /^\d{4}-\d{2}-\d{2}$/.test(date) ? new Date(`${date}T00:00:00`) : null;
}

function iso(date: Date): string {
    const m = String(date.getMonth() + 1).padStart(2, '0');
    const d = String(date.getDate()).padStart(2, '0');
    return `${date.getFullYear()}-${m}-${d}`;
}

const isWorkday = (d: Date) => d.getDay() !== 0 && d.getDay() !== 6;

// Mirrors `actions::leave::working_days` (Mon-Fri); the server is the source of truth.
const totalDays = computed(() => {
    const start = parse(form.start_date);
    const end = parse(form.end_date);
    if (!start || !end || end < start) return 0;
    let count = 0;
    for (const d = new Date(start); d <= end; d.setDate(d.getDate() + 1)) if (isWorkday(d)) count++;
    return count;
});

const suggestedReturn = computed(() => {
    const end = parse(form.end_date);
    if (!end) return '';
    const d = new Date(end);
    do d.setDate(d.getDate() + 1);
    while (!isWorkday(d));
    return iso(d);
});

const returnValue = computed({
    get: () => (returnTouched.value ? form.return_date : suggestedReturn.value),
    set: (value: string) => {
        returnTouched.value = true;
        form.return_date = value;
    },
});

function addRow() {
    if (handover.value.length < MAX_ROWS) handover.value.push({ description: '', due_date: '' });
}

function removeRow(index: number) {
    if (handover.value.length > 1) handover.value.splice(index, 1);
}

const canSave = computed(() => !!props.profile && !saving.value);

function submit() {
    if (!canSave.value) return;
    const payload = {
        ...form,
        leave_type_other: form.leave_type === 'other' ? form.leave_type_other : null,
        return_date: returnValue.value || null,
        handover_tasks: handover.value,
    };
    const options = {
        preserveScroll: true,
        onStart: () => {
            saving.value = true;
            for (const k of Object.keys(errors)) delete errors[k];
        },
        onFinish: () => (saving.value = false),
        onError: (bag: Record<string, string>) => Object.assign(errors, bag),
    };
    if (props.leave) router.put(`/leave/${props.leave.id}`, payload, options);
    else router.post('/leave', payload, options);
}
</script>

<template>
    <div class="flex flex-col gap-4">
        <div>
            <Link href="/leave" class="text-xs text-indigo-600 hover:underline dark:text-indigo-400">← Cuti</Link>
            <h1 class="text-2xl font-semibold text-zinc-900 dark:text-zinc-100">
                {{ leave ? 'Ubah Draf Cuti' : 'Ajukan Cuti' }}
            </h1>
        </div>

        <!-- Profil: diisi sekali, dipakai ulang -->
        <section :class="card">
            <div class="flex items-start justify-between gap-3">
                <div>
                    <h2 class="text-sm font-semibold text-zinc-900 dark:text-zinc-100">Profil untuk formulir</h2>
                    <p class="text-xs text-zinc-500">Diisi sekali, dipakai untuk semua pengajuan berikutnya.</p>
                </div>
                <button v-if="profile && !profileOpen" type="button" :class="btnSecondary" @click="profileOpen = true">
                    Ubah
                </button>
            </div>

            <dl v-if="profile && !profileOpen" class="mt-3 grid gap-3 text-sm sm:grid-cols-2 lg:grid-cols-3">
                <div>
                    <dt class="text-xs text-zinc-500">Nama</dt>
                    <dd>{{ profile.full_name }}</dd>
                </div>
                <div>
                    <dt class="text-xs text-zinc-500">NIP</dt>
                    <dd>{{ profile.nip }}</dd>
                </div>
                <div>
                    <dt class="text-xs text-zinc-500">Email kantor</dt>
                    <dd>{{ profile.office_email }}</dd>
                </div>
                <div>
                    <dt class="text-xs text-zinc-500">Departemen</dt>
                    <dd>{{ optionLabel(departments, profile.department_code) }}</dd>
                </div>
                <div>
                    <dt class="text-xs text-zinc-500">Jabatan</dt>
                    <dd>{{ optionLabel(positions, profile.position_code) }}</dd>
                </div>
                <div>
                    <dt class="text-xs text-zinc-500">Telepon</dt>
                    <dd>{{ profile.phone }}</dd>
                </div>
                <div class="sm:col-span-2 lg:col-span-3">
                    <dt class="text-xs text-zinc-500">Alamat</dt>
                    <dd>{{ profile.address }}</dd>
                </div>
            </dl>

            <form v-else class="mt-3 grid gap-3 sm:grid-cols-2 lg:grid-cols-3" @submit.prevent="saveProfile">
                <div>
                    <label :class="label" for="p-name">Nama lengkap</label>
                    <input id="p-name" v-model="profileForm.full_name" :class="inputClass" />
                    <p v-if="profileErrors.full_name" class="mt-1 text-xs text-red-600">
                        {{ profileErrors.full_name }}
                    </p>
                </div>
                <div>
                    <label :class="label" for="p-gender">Jenis kelamin</label>
                    <select id="p-gender" v-model="profileForm.gender" :class="inputClass">
                        <option value="" disabled>Pilih</option>
                        <option v-for="g in genders" :key="g" :value="g">{{ genderLabels[g] ?? g }}</option>
                    </select>
                    <p v-if="profileErrors.gender" class="mt-1 text-xs text-red-600">{{ profileErrors.gender }}</p>
                </div>
                <div>
                    <label :class="label" for="p-nip">NIP</label>
                    <input id="p-nip" v-model="profileForm.nip" :class="inputClass" />
                    <p v-if="profileErrors.nip" class="mt-1 text-xs text-red-600">{{ profileErrors.nip }}</p>
                </div>
                <div>
                    <label :class="label" for="p-bplace">Tempat lahir</label>
                    <input id="p-bplace" v-model="profileForm.birth_place" :class="inputClass" />
                    <p v-if="profileErrors.birth_place" class="mt-1 text-xs text-red-600">
                        {{ profileErrors.birth_place }}
                    </p>
                </div>
                <div>
                    <label :class="label" for="p-bdate">Tanggal lahir</label>
                    <DateInput id="p-bdate" v-model="profileForm.birth_date" :class="inputClass" />
                    <p v-if="profileErrors.birth_date" class="mt-1 text-xs text-red-600">
                        {{ profileErrors.birth_date }}
                    </p>
                </div>
                <div>
                    <label :class="label" for="p-email">Email kantor</label>
                    <input id="p-email" v-model="profileForm.office_email" type="email" :class="inputClass" />
                    <p v-if="profileErrors.office_email" class="mt-1 text-xs text-red-600">
                        {{ profileErrors.office_email }}
                    </p>
                </div>
                <div>
                    <label :class="label" for="p-dept">Departemen</label>
                    <select id="p-dept" v-model="profileForm.department_code" :class="inputClass">
                        <option value="" disabled>Pilih</option>
                        <option v-for="d in departments" :key="d.code" :value="d.code">{{ d.label }}</option>
                    </select>
                    <p v-if="profileErrors.department_code" class="mt-1 text-xs text-red-600">
                        {{ profileErrors.department_code }}
                    </p>
                </div>
                <div>
                    <label :class="label" for="p-pos">Jabatan</label>
                    <select id="p-pos" v-model="profileForm.position_code" :class="inputClass">
                        <option value="" disabled>Pilih</option>
                        <option v-for="p in positions" :key="p.code" :value="p.code">{{ p.label }}</option>
                    </select>
                    <p v-if="profileErrors.position_code" class="mt-1 text-xs text-red-600">
                        {{ profileErrors.position_code }}
                    </p>
                </div>
                <div>
                    <label :class="label" for="p-phone">Telepon</label>
                    <input id="p-phone" v-model="profileForm.phone" :class="inputClass" />
                    <p v-if="profileErrors.phone" class="mt-1 text-xs text-red-600">{{ profileErrors.phone }}</p>
                </div>
                <div>
                    <label :class="label" for="p-ophone">Telepon kantor (opsional)</label>
                    <input id="p-ophone" v-model="profileForm.office_phone" :class="inputClass" />
                </div>
                <div class="sm:col-span-2">
                    <label :class="label" for="p-addr">Alamat</label>
                    <textarea id="p-addr" v-model="profileForm.address" rows="2" :class="inputClass"></textarea>
                    <p v-if="profileErrors.address" class="mt-1 text-xs text-red-600">{{ profileErrors.address }}</p>
                </div>
                <div class="flex items-end gap-2 sm:col-span-2 lg:col-span-3">
                    <button type="submit" :class="btnPrimary" :disabled="profileSaving">Simpan Profil</button>
                    <button v-if="profile" type="button" :class="btnSecondary" @click="profileOpen = false">
                        Batal
                    </button>
                </div>
            </form>
        </section>

        <form class="flex flex-col gap-4" @submit.prevent="submit">
            <!-- Atasan: default dari simpanan atau Lead; Simpan langsung ke database -->
            <section :class="card">
                <div class="flex items-start justify-between gap-3">
                    <div>
                        <h2 class="text-sm font-semibold text-zinc-900 dark:text-zinc-100">Atasan</h2>
                        <p class="text-xs text-zinc-500">
                            Terisi otomatis; perubahan yang disimpan dipakai untuk pengajuan berikutnya.
                        </p>
                    </div>
                    <button v-if="!supervisorEditing" type="button" :class="btnSecondary" @click="editSupervisor">
                        Ubah
                    </button>
                </div>
                <dl v-if="!supervisorEditing" class="mt-3 grid gap-3 text-sm sm:grid-cols-2">
                    <div>
                        <dt class="text-xs text-zinc-500">Nama</dt>
                        <dd>{{ form.supervisor_name }}</dd>
                    </div>
                    <div>
                        <dt class="text-xs text-zinc-500">Email</dt>
                        <dd>{{ form.supervisor_email }}</dd>
                    </div>
                </dl>
                <div v-else class="mt-3 grid gap-3 sm:grid-cols-2">
                    <div>
                        <label :class="label" for="l-sup">Nama Atasan</label>
                        <input
                            id="l-sup"
                            @keydown.enter.prevent="profile && saveSupervisor()"
                            v-model="form.supervisor_name"
                            :class="inputClass"
                        />
                        <p v-if="errors.supervisor_name" class="mt-1 text-xs text-red-600">
                            {{ errors.supervisor_name }}
                        </p>
                    </div>
                    <div>
                        <label :class="label" for="l-supmail">Email Atasan</label>
                        <input
                            id="l-supmail"
                            @keydown.enter.prevent="profile && saveSupervisor()"
                            v-model="form.supervisor_email"
                            type="email"
                            :class="inputClass"
                        />
                        <p v-if="errors.supervisor_email" class="mt-1 text-xs text-red-600">
                            {{ errors.supervisor_email }}
                        </p>
                    </div>
                    <div class="flex flex-wrap items-center gap-2 sm:col-span-2">
                        <button
                            type="button"
                            :class="btnPrimary"
                            :disabled="!profile || supervisorSaving"
                            @click="saveSupervisor"
                        >
                            Simpan
                        </button>
                        <button type="button" :class="btnSecondary" @click="cancelSupervisor">Batal</button>
                        <p v-if="!profile" class="text-xs text-amber-700 dark:text-amber-400">
                            Simpan profil dulu agar atasan bisa disimpan.
                        </p>
                    </div>
                </div>
            </section>

            <!-- Pengajuan: urut apa, kapan, kenapa, siapa pengganti -->
            <section :class="card">
                <h2 class="mb-3 text-sm font-semibold text-zinc-900 dark:text-zinc-100">Pengajuan Cuti</h2>
                <div class="divide-y divide-zinc-200 dark:divide-zinc-800">
                    <div class="py-4 first:pt-0 last:pb-0">
                        <h3 :class="subheading">1. Jenis Cuti</h3>
                        <div class="grid gap-3 sm:grid-cols-2">
                            <div>
                                <label :class="label" for="l-type">Keperluan cuti</label>
                                <select id="l-type" v-model="form.leave_type" :class="inputClass">
                                    <option v-for="o in leave_types" :key="o.code" :value="o.code">
                                        {{ o.label }}
                                    </option>
                                </select>
                                <p v-if="errors.leave_type" class="mt-1 text-xs text-red-600">
                                    {{ errors.leave_type }}
                                </p>
                            </div>
                            <div>
                                <label :class="label" for="l-office">Lokasi kerja</label>
                                <select id="l-office" v-model="form.office_location" :class="inputClass">
                                    <option v-for="o in office_locations" :key="o.code" :value="o.code">
                                        {{ o.label }}
                                    </option>
                                </select>
                                <p v-if="errors.office_location" class="mt-1 text-xs text-red-600">
                                    {{ errors.office_location }}
                                </p>
                            </div>
                            <div v-if="form.leave_type === 'other'" class="sm:col-span-2">
                                <label :class="label" for="l-other">Sebutkan jenis cuti</label>
                                <input id="l-other" v-model="form.leave_type_other" :class="inputClass" />
                                <p v-if="errors.leave_type_other" class="mt-1 text-xs text-red-600">
                                    {{ errors.leave_type_other }}
                                </p>
                            </div>
                        </div>
                    </div>
                    <div class="py-4 first:pt-0 last:pb-0">
                        <h3 :class="subheading">2. Periode Cuti</h3>
                        <div class="grid gap-3 sm:grid-cols-2 lg:grid-cols-4">
                            <div>
                                <label :class="label" for="l-start">Mulai cuti</label>
                                <DateInput id="l-start" v-model="form.start_date" :class="inputClass" />
                                <p v-if="errors.start_date" class="mt-1 text-xs text-red-600">
                                    {{ errors.start_date }}
                                </p>
                            </div>
                            <div>
                                <label :class="label" for="l-end">Selesai cuti</label>
                                <DateInput id="l-end" v-model="form.end_date" :class="inputClass" />
                                <p v-if="errors.end_date" class="mt-1 text-xs text-red-600">{{ errors.end_date }}</p>
                            </div>
                            <div>
                                <label :class="label" for="l-return">Masuk kembali</label>
                                <DateInput id="l-return" v-model="returnValue" :class="inputClass" />
                                <p v-if="errors.return_date" class="mt-1 text-xs text-red-600">
                                    {{ errors.return_date }}
                                </p>
                            </div>
                            <div>
                                <span :class="label">Total hari kerja</span>
                                <p class="py-2 text-sm font-semibold text-zinc-900 dark:text-zinc-100">
                                    {{ totalDays }} hari
                                </p>
                            </div>
                        </div>
                    </div>
                    <div class="py-4 first:pt-0 last:pb-0">
                        <h3 :class="subheading">3. Keterangan</h3>
                        <div class="grid gap-3 grid-cols-1">
                            <div>
                                <label :class="label" for="l-notes">Keterangan cuti</label>
                                <textarea id="l-notes" v-model="form.notes" rows="2" :class="inputClass"></textarea>
                                <p v-if="errors.notes" class="mt-1 text-xs text-red-600">{{ errors.notes }}</p>
                            </div>
                            <div>
                                <label :class="label" for="l-dest">Alamat yang dituju</label>
                                <textarea
                                    id="l-dest"
                                    v-model="form.destination"
                                    rows="2"
                                    :class="inputClass"
                                ></textarea>
                                <p v-if="errors.destination" class="mt-1 text-xs text-red-600">
                                    {{ errors.destination }}
                                </p>
                            </div>
                        </div>
                    </div>
                    <div class="py-4 first:pt-0 last:pb-0">
                        <h3 :class="subheading">4. Karyawan Pengganti</h3>
                        <div class="grid gap-3 sm:grid-cols-2">
                            <div>
                                <label :class="label" for="l-repl">Nama</label>
                                <input id="l-repl" v-model="form.replacement_name" :class="inputClass" />
                                <p v-if="errors.replacement_name" class="mt-1 text-xs text-red-600">
                                    {{ errors.replacement_name }}
                                </p>
                            </div>
                            <div>
                                <label :class="label" for="l-replmail">Email</label>
                                <input
                                    id="l-replmail"
                                    v-model="form.replacement_email"
                                    type="email"
                                    :class="inputClass"
                                />
                                <p v-if="errors.replacement_email" class="mt-1 text-xs text-red-600">
                                    {{ errors.replacement_email }}
                                </p>
                            </div>
                            <div>
                                <label :class="label" for="l-repldept">Departemen</label>
                                <select id="l-repldept" v-model="form.replacement_department_code" :class="inputClass">
                                    <option value="" disabled>Pilih</option>
                                    <option v-for="o in departments" :key="o.code" :value="o.code">
                                        {{ o.label }}
                                    </option>
                                </select>
                                <p v-if="errors.replacement_department_code" class="mt-1 text-xs text-red-600">
                                    {{ errors.replacement_department_code }}
                                </p>
                            </div>
                            <div>
                                <label :class="label" for="l-replpos">Jabatan</label>
                                <select id="l-replpos" v-model="form.replacement_position_code" :class="inputClass">
                                    <option value="" disabled>Pilih</option>
                                    <option v-for="o in positions" :key="o.code" :value="o.code">{{ o.label }}</option>
                                </select>
                                <p v-if="errors.replacement_position_code" class="mt-1 text-xs text-red-600">
                                    {{ errors.replacement_position_code }}
                                </p>
                            </div>
                        </div>
                    </div>
                </div>
            </section>

            <!-- Form PTK -->
            <section :class="card">
                <div class="mb-3 flex items-center justify-between">
                    <div>
                        <h2 class="text-sm font-semibold text-zinc-900 dark:text-zinc-100">
                            Form PTK — Pendelegasian Tugas
                        </h2>
                        <p class="text-xs text-zinc-500">Tugas yang didelegasikan ke pengganti selama cuti.</p>
                    </div>
                    <button type="button" :class="btnSecondary" :disabled="handover.length >= MAX_ROWS" @click="addRow">
                        Tambah baris
                    </button>
                </div>
                <p v-if="errors.handover_tasks" class="mb-2 text-xs text-red-600">{{ errors.handover_tasks }}</p>
                <div v-for="(row, i) in handover" :key="i" class="mb-3 grid gap-2 sm:grid-cols-[1fr_11rem_auto]">
                    <div>
                        <label :class="label" :for="`h-desc-${i}`">Uraian tugas #{{ i + 1 }}</label>
                        <input :id="`h-desc-${i}`" v-model="row.description" :class="inputClass" />
                        <p v-if="errors[`handover_tasks.${i}.description`]" class="mt-1 text-xs text-red-600">
                            {{ errors[`handover_tasks.${i}.description`] }}
                        </p>
                    </div>
                    <div>
                        <label :class="label" :for="`h-due-${i}`">Tenggat</label>
                        <DateInput :id="`h-due-${i}`" v-model="row.due_date" :class="inputClass" />
                        <p v-if="errors[`handover_tasks.${i}.due_date`]" class="mt-1 text-xs text-red-600">
                            {{ errors[`handover_tasks.${i}.due_date`] }}
                        </p>
                    </div>
                    <div class="flex items-end">
                        <button
                            type="button"
                            :class="btnSecondary"
                            :disabled="handover.length === 1"
                            :aria-label="`Hapus baris ${i + 1}`"
                            @click="removeRow(i)"
                        >
                            Hapus
                        </button>
                    </div>
                </div>
            </section>

            <p v-if="errors.profile" class="text-sm text-red-600">{{ errors.profile }}</p>
            <p v-if="!profile" class="text-sm text-amber-700 dark:text-amber-400">
                Simpan profil dulu sebelum menyimpan draf.
            </p>
            <div class="flex gap-2">
                <button type="submit" :class="btnPrimary" :disabled="!canSave">Simpan Draf</button>
                <Link :href="leave ? `/leave/${leave.id}` : '/leave'" :class="btnSecondary">Batal</Link>
            </div>
        </form>
    </div>
</template>
