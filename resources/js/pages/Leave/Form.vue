<script setup lang="ts">
import { Link, router } from '@inertiajs/vue3';
import { computed, nextTick, reactive, ref, watch } from 'vue';

import BackButton from '@/components/leave/BackButton.vue';
import PaperChoices from '@/components/leave/PaperChoices.vue';
import PaperRow from '@/components/leave/PaperRow.vue';
import type { HandoverTask, LeaveDetail } from '@/components/leave/leave';
import DateInput from '@/components/ui/DateInput.vue';
import SelectMenu from '@/components/ui/SelectMenu.vue';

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
    /** Master Holiday: ISO date -> name. */
    holidays: Record<string, string>;
    default_name: string;
    default_email: string;
}>();

const PTK_ROWS = 10;
const genderLabels: Record<string, string> = { male: 'Laki-laki', female: 'Perempuan' };
const genderOptions = props.genders.map((code) => ({ code, label: genderLabels[code] ?? code }));

const profile = reactive({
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
    // Draft value, else the default the server picked (saved supervisor, then the team Lead's profile).
    supervisor_name: props.leave?.supervisor_name ?? props.supervisor?.name ?? '',
    supervisor_email: props.leave?.supervisor_email ?? props.supervisor?.email ?? '',
    notes: props.leave?.notes ?? '',
    destination: props.leave?.destination ?? '',
});

const tasks = reactive<HandoverTask[]>(
    Array.from({ length: PTK_ROWS }, (_, i) => ({
        description: props.leave?.handover_tasks[i]?.description ?? '',
        due_date: props.leave?.handover_tasks[i]?.due_date ?? '',
    })),
);

// ---- dates ----
function parse(date: string): Date | null {
    return /^\d{4}-\d{2}-\d{2}$/.test(date) ? new Date(`${date}T00:00:00`) : null;
}

function iso(date: Date): string {
    const m = String(date.getMonth() + 1).padStart(2, '0');
    const d = String(date.getDate()).padStart(2, '0');
    return `${date.getFullYear()}-${m}-${d}`;
}

function longDate(date: string): string {
    return parse(date)?.toLocaleDateString('id-ID', { day: 'numeric', month: 'long', year: 'numeric' }) ?? '';
}

const isWorkday = (d: Date) => d.getDay() !== 0 && d.getDay() !== 6 && !props.holidays[iso(d)];

// Mirrors `actions::leave::working_days` (Mon-Fri, minus holidays); the server is the source of truth.
const countedDays = computed(() => {
    const start = parse(form.start_date);
    const end = parse(form.end_date);
    if (!start || !end || end < start) return 0;
    let count = 0;
    for (const d = new Date(start); d <= end; d.setDate(d.getDate() + 1)) if (isWorkday(d)) count++;
    return count;
});

// Editable. New dates bring back the automatic count.
const totalDays = ref<number | string>(props.leave?.total_days ?? countedDays.value);
function onTotalDays(event: Event) {
    const field = event.target as HTMLInputElement;
    totalDays.value = field.value = field.value.replace(/\D/g, '');
}
watch([() => form.start_date, () => form.end_date], () => (totalDays.value = countedDays.value));

const suggestedReturn = computed(() => {
    const end = parse(form.end_date);
    if (!end) return '';
    const d = new Date(end);
    do d.setDate(d.getDate() + 1);
    while (!isWorkday(d));
    return iso(d);
});

const returnTouched = ref(!!props.leave);
const returnValue = computed({
    get: () => (returnTouched.value ? form.return_date : suggestedReturn.value),
    set: (value: string) => {
        returnTouched.value = true;
        form.return_date = value;
    },
});

// A new end date brings back the automatic return date, as it does for the total.
watch(
    () => form.end_date,
    () => (returnTouched.value = false),
);

const labelOf = (options: Option[], code: string) => options.find((o) => o.code === code)?.label ?? '';

// ---- errors ----
const FIELD_NAMES: Record<string, string> = {
    office_location: 'Lokasi kerja',
    full_name: 'Nama lengkap',
    nip: 'NIP',
    gender: 'Jenis kelamin',
    birth_place: 'Tempat lahir',
    phone: 'No HP',
    birth_date: 'Tanggal lahir',
    office_email: 'Email',
    address: 'Alamat lengkap',
    department_code: 'Departemen / Divisi',
    position_code: 'Jabatan',
    supervisor_name: 'Nama atasan',
    supervisor_email: 'Email atasan',
    start_date: 'Tanggal mulai cuti',
    end_date: 'Cuti sampai tanggal',
    total_days: 'Hari total cuti',
    return_date: 'Tanggal kembali kerja',
    leave_type: 'Keperluan cuti',
    leave_type_other: 'Jenis cuti lain',
    notes: 'Keterangan cuti',
    destination: 'Alamat yang dituju',
    replacement_name: 'Nama karyawan pengganti',
    replacement_email: 'Email karyawan pengganti',
    replacement_department_code: 'Departemen pengganti',
    replacement_position_code: 'Jabatan pengganti',
};
const errors = reactive<Record<string, string>>({});
const summary = ref<HTMLElement | null>(null);

const errorList = computed(() =>
    Object.entries(errors).map(([field, message]) => {
        const row = /^task-(\d+)-/.exec(field);
        const name = row ? `Uraian pekerjaan baris ${Number(row[1]) + 1}` : FIELD_NAMES[field];
        return { field, text: name ? `${name}: ${message}` : message };
    }),
);

function clearErrors() {
    for (const key of Object.keys(errors)) delete errors[key];
}

async function showErrors(found: Record<string, string>) {
    Object.assign(errors, found);
    await nextTick();
    summary.value?.focus();
}

function goTo(field: string) {
    document.getElementById(`f-${field}`)?.focus();
}

/** Sheet rows that carry something, with the line they sit on. */
const usedTasks = computed(() =>
    tasks.map((task, line) => ({ ...task, line })).filter((t) => t.description.trim() || t.due_date),
);

function check(): Record<string, string> {
    const found: Record<string, string> = {};
    const values: Record<string, string> = {
        ...profile,
        ...form,
        return_date: returnValue.value,
        total_days: String(totalDays.value),
    };
    for (const field of Object.keys(FIELD_NAMES)) {
        if (field === 'leave_type_other' && form.leave_type !== 'other') continue;
        if (!values[field]?.trim()) found[field] = 'Wajib diisi';
        else if (field.endsWith('email') && !/@(?!taskmgr\.local\s*$)/.test(values[field])) {
            found[field] = 'Isi email asli, contoh nama@sismedika.com';
        }
    }
    if (form.start_date && form.end_date && form.end_date < form.start_date) {
        found.end_date = 'Tidak boleh sebelum tanggal mulai';
    }
    if (!usedTasks.value.length) found['task-0-description'] = 'Isi minimal satu tugas';
    for (const task of usedTasks.value) {
        if (!task.description.trim()) found[`task-${task.line}-description`] = 'Tugas wajib diisi';
        if (!task.due_date) found[`task-${task.line}-due_date`] = 'Jatuh tempo wajib diisi';
    }
    return found;
}

/** Server field names -> fields on the sheet. */
function fromServer(bag: Record<string, string>): Record<string, string> {
    const lines = usedTasks.value.map((t) => t.line);
    return Object.fromEntries(
        Object.entries(bag).map(([key, message]) => {
            const row = /^handover_tasks\.(\d+)\.(\w+)$/.exec(key);
            if (row) return [`task-${lines[Number(row[1])] ?? 0}-${row[2]}`, message];
            if (key === 'handover_tasks') return ['task-0-description', message];
            return [key.replace(/^profile\./, ''), message];
        }),
    );
}

// ---- save ----
const saving = ref(false);

function submit() {
    if (saving.value) return;
    clearErrors();
    const found = check();
    if (Object.keys(found).length) {
        void showErrors(found);
        return;
    }
    const payload = {
        ...form,
        leave_type_other: form.leave_type === 'other' ? form.leave_type_other : null,
        return_date: returnValue.value,
        total_days: Number(totalDays.value),
        handover_tasks: usedTasks.value.map(({ description, due_date }) => ({ description, due_date })),
        profile: { ...profile },
    };
    const options = {
        preserveScroll: true,
        onStart: () => (saving.value = true),
        onFinish: () => (saving.value = false),
        onError: (bag: Record<string, string>) => void showErrors(fromServer(bag)),
    };
    if (props.leave) router.put(`/leave/${props.leave.id}`, payload, options);
    else router.post('/leave', payload, options);
}

/**
 * Answers are written in black on white. The inset shadow paints the field, because Chrome tints
 * autofilled inputs blue and ignores `background` there. `!` beats the dark-mode input rules in app.css.
 */
const ink =
    'w-full bg-transparent! text-base text-neutral-900! transition-colors duration-150 placeholder:text-neutral-400! autofill:[-webkit-text-fill-color:#171717] sm:text-sm';
const fill = (field: string) =>
    errors[field] ? 'shadow-[inset_0_0_0_100px_#fef2f2]!' : 'shadow-[inset_0_0_0_100px_#ffffff]!';
const input = (field: string) => [
    ink,
    fill(field),
    'min-h-9 border-0 border-b px-1 py-1.5 outline-none! focus:border-solid focus:border-neutral-900!',
    errors[field] ? 'border-red-600!' : 'border-dotted border-neutral-400! hover:border-neutral-700!',
];
const area = (field: string) => [
    ink,
    fill(field),
    'block rounded-lg border px-3 py-2 outline-none! focus:border-neutral-900!',
    errors[field] ? 'border-red-600!' : 'border-neutral-300! hover:border-neutral-500!',
];
const describe = (field: string) => ({
    id: `f-${field}`,
    'aria-invalid': !!errors[field],
    'aria-describedby': errors[field] ? `e-${field}` : undefined,
});

const absent = computed(() => [
    ['Nama Karyawan', profile.full_name],
    ['Departemen / Divisi', labelOf(props.departments, profile.department_code)],
    ['Jabatan', labelOf(props.positions, profile.position_code)],
    ['Tanggal Mulai Cuti', longDate(form.start_date)],
    ['Tgl Kembali Kerja', longDate(returnValue.value)],
]);

const approvals = computed(() => [
    { title: 'Atasan Langsung', name: form.supervisor_name },
    { title: 'Pemohon Cuti', name: profile.full_name },
    { title: 'Head of Divisi', name: '' },
    { title: 'CEO / COO / CTO', name: '' },
]);
const handoverSigns = computed(() => [
    { title: 'Karyawan Cuti', name: profile.full_name },
    { title: 'Didelegasikan', name: form.replacement_name },
    { title: 'CEO / COO / CTO', name: '' },
    { title: 'Head of Divisi', name: '' },
]);
/** Table cells carry their own lines, so focus is an outline inside the cell. */
const cell = (field: string) => [
    ink,
    fill(field),
    'min-h-10 border-0 px-3 py-2 outline-none! focus:outline-1! focus:-outline-offset-2! focus:outline-neutral-900! focus:outline-solid!',
];

const paper =
    'mx-auto w-full max-w-4xl rounded-lg bg-white p-5 text-neutral-900 shadow-xl ring-1 shadow-neutral-900/10 ring-neutral-900/5 [color-scheme:light] sm:px-14 sm:py-12';
const rule = 'border-b-2 border-neutral-800 pb-1.5 text-sm font-bold tracking-wide text-neutral-900 uppercase';
const signBox = 'flex h-32 flex-col justify-between rounded-2xl border border-neutral-300 p-3 text-center';
const signName = 'truncate border-t border-neutral-300 pt-1.5 text-xs';
</script>

<template>
    <div class="flex flex-col gap-6">
        <div class="mx-auto w-full max-w-4xl">
            <BackButton :href="leave ? `/leave/${leave.id}` : '/leave'" />
            <h1 class="mt-4 text-2xl font-semibold text-zinc-900 dark:text-zinc-100">
                {{ leave ? 'Ubah Draf Cuti' : 'Ajukan Cuti' }}
            </h1>
            <p class="mt-1 text-sm text-zinc-600 dark:text-zinc-400">
                Isi langsung di atas formulir. Data diri dan atasan tersimpan untuk pengajuan berikutnya.
            </p>
        </div>

        <div
            v-if="errorList.length"
            ref="summary"
            role="alert"
            tabindex="-1"
            class="mx-auto w-full max-w-4xl rounded-2xl bg-red-50 p-4 text-sm text-red-800 focus:outline-none dark:bg-red-950/60 dark:text-red-200"
        >
            <p class="font-semibold">Belum tersimpan, periksa {{ errorList.length }} isian ini:</p>
            <ul class="mt-2 list-inside list-disc sm:columns-2">
                <li v-for="item in errorList" :key="item.field">
                    <a :href="`#f-${item.field}`" class="underline" @click.prevent="goTo(item.field)">{{
                        item.text
                    }}</a>
                </li>
            </ul>
        </div>

        <form class="flex flex-col gap-8" novalidate @submit.prevent="submit">
            <!-- Halaman 1 -->
            <section :class="paper" aria-labelledby="page-1">
                <header class="grid items-center gap-4 sm:grid-cols-[1fr_auto_1fr]">
                    <div class="flex items-center gap-3">
                        <img src="/images/sismedika.png" alt="Sismedika" width="177" height="123" class="h-14 w-auto" />
                        <p class="text-xs leading-snug text-neutral-500">
                            <span class="block font-bold text-neutral-900">PT. SISTEM INTEGRASI MEDIKA</span>
                            Jl. Letnan Sutopo Ruko Barcelona Blok E9 No.53
                        </p>
                    </div>
                    <h2 id="page-1" class="text-lg font-bold tracking-wide sm:text-center">FORM PERMOHONAN CUTI</h2>
                    <div class="sm:justify-self-end" role="radiogroup" aria-label="Lokasi kerja">
                        <PaperChoices
                            v-model="form.office_location"
                            field="office_location"
                            class=""
                            :options="office_locations"
                            :invalid="!!errors.office_location"
                        />
                        <p
                            v-if="errors.office_location"
                            id="e-office_location"
                            class="text-xs font-medium text-red-700"
                        >
                            {{ errors.office_location }}
                        </p>
                    </div>
                </header>

                <h3 :class="[rule, 'mt-8']">Data Pemohon Cuti</h3>
                <div class="mt-3 grid gap-x-8 gap-y-1.5 lg:grid-cols-2">
                    <PaperRow label="Nama Lengkap" field="full_name" :error="errors.full_name"
                        ><input
                            v-model="profile.full_name"
                            v-bind="describe('full_name')"
                            maxlength="255"
                            autocomplete="name"
                            :class="input('full_name')"
                    /></PaperRow>
                    <PaperRow label="NIP" field="nip" :error="errors.nip"
                        ><input v-model="profile.nip" v-bind="describe('nip')" maxlength="50" :class="input('nip')"
                    /></PaperRow>
                    <PaperRow label="Jenis Kelamin" field="gender" group :error="errors.gender"
                        ><PaperChoices
                            v-model="profile.gender"
                            field="gender"
                            class="grid-cols-2"
                            :options="genderOptions"
                            :invalid="!!errors.gender"
                    /></PaperRow>
                    <PaperRow label="Telepon" field="office_phone" :error="errors.office_phone"
                        ><input
                            v-model="profile.office_phone"
                            v-bind="describe('office_phone')"
                            type="tel"
                            maxlength="50"
                            placeholder="Opsional"
                            :class="input('office_phone')"
                    /></PaperRow>
                    <PaperRow label="Tempat Lahir" field="birth_place" :error="errors.birth_place"
                        ><input
                            v-model="profile.birth_place"
                            v-bind="describe('birth_place')"
                            maxlength="255"
                            :class="input('birth_place')"
                    /></PaperRow>
                    <PaperRow label="No HP" field="phone" :error="errors.phone"
                        ><input
                            v-model="profile.phone"
                            v-bind="describe('phone')"
                            type="tel"
                            maxlength="50"
                            autocomplete="tel"
                            :class="input('phone')"
                    /></PaperRow>
                    <PaperRow label="Tanggal Lahir" field="birth_date" :error="errors.birth_date"
                        ><DateInput
                            variant="plain"
                            v-model="profile.birth_date"
                            v-bind="describe('birth_date')"
                            :class="input('birth_date')"
                    /></PaperRow>
                    <PaperRow label="Email" field="office_email" :error="errors.office_email"
                        ><input
                            v-model="profile.office_email"
                            v-bind="describe('office_email')"
                            type="email"
                            maxlength="255"
                            autocomplete="email"
                            :class="input('office_email')"
                    /></PaperRow>
                    <PaperRow label="Alamat Lengkap" field="address" class="lg:col-span-2" :error="errors.address"
                        ><input
                            v-model="profile.address"
                            v-bind="describe('address')"
                            maxlength="1000"
                            :class="input('address')"
                    /></PaperRow>
                </div>
                <div class="mt-4 flex flex-col gap-3">
                    <PaperRow label="Departemen / Divisi" field="department_code" group :error="errors.department_code"
                        ><PaperChoices
                            v-model="profile.department_code"
                            field="department_code"
                            class="min-[420px]:grid-cols-2 lg:grid-flow-col lg:grid-cols-4 lg:grid-rows-3"
                            :options="departments"
                            :invalid="!!errors.department_code"
                    /></PaperRow>
                    <PaperRow label="Jabatan" field="position_code" group :error="errors.position_code"
                        ><PaperChoices
                            v-model="profile.position_code"
                            field="position_code"
                            class="min-[420px]:grid-cols-2 lg:grid-cols-4"
                            :options="positions"
                            :invalid="!!errors.position_code"
                    /></PaperRow>
                </div>
                <div class="mt-3 grid gap-x-8 gap-y-1.5 lg:grid-cols-2">
                    <PaperRow label="Nama Atasan" field="supervisor_name" :error="errors.supervisor_name"
                        ><input
                            v-model="form.supervisor_name"
                            v-bind="describe('supervisor_name')"
                            maxlength="255"
                            :class="input('supervisor_name')"
                    /></PaperRow>
                    <PaperRow
                        label="Email Atasan"
                        field="supervisor_email"
                        hint="Untuk kirim tanda tangan, tidak dicetak."
                        :error="errors.supervisor_email"
                        ><input
                            v-model="form.supervisor_email"
                            v-bind="describe('supervisor_email')"
                            type="email"
                            maxlength="255"
                            :class="input('supervisor_email')"
                    /></PaperRow>
                </div>

                <h3 :class="[rule, 'mt-8']">Pemohon Cuti</h3>
                <div class="mt-3 grid gap-x-8 gap-y-1.5 lg:grid-cols-2">
                    <PaperRow label="Tanggal Mulai Cuti" field="start_date" :error="errors.start_date"
                        ><DateInput
                            variant="plain"
                            v-model="form.start_date"
                            :holidays="holidays"
                            v-bind="describe('start_date')"
                            :class="input('start_date')"
                    /></PaperRow>
                    <PaperRow
                        label="Hari Total Cuti"
                        field="total_days"
                        class="lg:row-span-2"
                        hint="Otomatis Senin–Jumat, tanggal merah tidak dihitung."
                        :error="errors.total_days"
                        ><input
                            :value="totalDays"
                            v-bind="describe('total_days')"
                            type="text"
                            inputmode="numeric"
                            maxlength="3"
                            autocomplete="off"
                            @input="onTotalDays"
                            :class="input('total_days')"
                    /></PaperRow>
                    <PaperRow label="Cuti sampai Tanggal" field="end_date" :error="errors.end_date"
                        ><DateInput
                            variant="plain"
                            v-model="form.end_date"
                            :holidays="holidays"
                            v-bind="describe('end_date')"
                            :class="input('end_date')"
                    /></PaperRow>
                    <PaperRow label="Tgl Kembali Kerja" field="return_date" :error="errors.return_date"
                        ><DateInput
                            variant="plain"
                            v-model="returnValue"
                            :holidays="holidays"
                            v-bind="describe('return_date')"
                            :class="input('return_date')"
                    /></PaperRow>
                </div>
                <div class="mt-3 flex flex-col gap-3">
                    <PaperRow label="Keperluan Cuti" field="leave_type" group :error="errors.leave_type"
                        ><PaperChoices
                            v-model="form.leave_type"
                            field="leave_type"
                            class="min-[420px]:grid-cols-2 lg:grid-cols-3"
                            :options="leave_types"
                            :invalid="!!errors.leave_type"
                    /></PaperRow>
                    <PaperRow
                        v-if="form.leave_type === 'other'"
                        label="Jenis Cuti Lain"
                        field="leave_type_other"
                        :error="errors.leave_type_other"
                        ><input
                            v-model="form.leave_type_other"
                            v-bind="describe('leave_type_other')"
                            maxlength="255"
                            :class="input('leave_type_other')"
                    /></PaperRow>
                    <PaperRow label="Keterangan Cuti" field="notes" :error="errors.notes">
                        <textarea
                            v-model="form.notes"
                            v-bind="describe('notes')"
                            rows="3"
                            maxlength="2000"
                            :class="area('notes')"
                        ></textarea>
                    </PaperRow>
                    <PaperRow label="Alamat Yang Dituju" field="destination" :error="errors.destination">
                        <textarea
                            v-model="form.destination"
                            v-bind="describe('destination')"
                            rows="3"
                            maxlength="1000"
                            :class="area('destination')"
                        ></textarea>
                    </PaperRow>
                </div>

                <h3 :class="[rule, 'mt-8']">Persetujuan</h3>
                <p class="mt-2 text-xs text-neutral-500">Ditandatangani lewat Documenso setelah pengajuan dikirim.</p>
                <div class="mt-3 grid grid-cols-2 gap-3 lg:grid-cols-4">
                    <div v-for="box in approvals" :key="box.title" :class="signBox">
                        <span class="text-xs font-semibold text-neutral-700">{{ box.title }}</span>
                        <span :class="[signName, 'text-neutral-900']">{{ box.name || '\u00a0' }}</span>
                    </div>
                </div>
                <p class="mt-8 flex justify-between text-xs text-neutral-500">
                    <span>FO.001/HRD/SIS/VIII/2024</span><span>Halaman 1 dari 2</span>
                </p>
            </section>

            <!-- Halaman 2: Form PTK -->
            <section :class="paper" aria-labelledby="page-2">
                <h2 id="page-2" class="text-center text-lg font-bold tracking-wide">FORM PENDELEGASIAN TUGAS KERJA</h2>

                <div class="mt-8 grid gap-8 lg:grid-cols-2">
                    <div>
                        <h3 :class="rule">Karyawan yang Cuti</h3>
                        <dl class="mt-3 flex flex-col gap-1.5">
                            <div
                                v-for="item in absent"
                                :key="item[0]"
                                class="grid gap-x-2 sm:grid-cols-[9.5rem_0.5rem_minmax(0,1fr)]"
                            >
                                <dt class="py-1.5 text-sm text-neutral-600">{{ item[0] }}</dt>
                                <span class="hidden py-1.5 text-sm text-neutral-400 sm:block" aria-hidden="true"
                                    >:</span
                                >
                                <dd class="min-h-9 px-1 py-1.5 text-sm break-words text-neutral-900">
                                    {{ item[1] || '–' }}
                                </dd>
                            </div>
                        </dl>
                        <p class="mt-1 text-xs text-neutral-500">Terisi otomatis dari halaman 1.</p>
                    </div>
                    <div>
                        <h3 :class="rule">Karyawan yang Didelegasikan</h3>
                        <div class="mt-3 flex flex-col gap-1.5">
                            <PaperRow label="Nama Karyawan" field="replacement_name" :error="errors.replacement_name"
                                ><input
                                    v-model="form.replacement_name"
                                    v-bind="describe('replacement_name')"
                                    maxlength="255"
                                    :class="input('replacement_name')"
                            /></PaperRow>
                            <PaperRow
                                label="Departemen / Divisi"
                                field="replacement_department_code"
                                :error="errors.replacement_department_code"
                                ><SelectMenu
                                    variant="plain"
                                    v-model="form.replacement_department_code"
                                    v-bind="describe('replacement_department_code')"
                                    :options="departments"
                                    :class="input('replacement_department_code')"
                            /></PaperRow>
                            <PaperRow
                                label="Jabatan"
                                field="replacement_position_code"
                                :error="errors.replacement_position_code"
                                ><SelectMenu
                                    variant="plain"
                                    v-model="form.replacement_position_code"
                                    v-bind="describe('replacement_position_code')"
                                    :options="positions"
                                    :class="input('replacement_position_code')"
                            /></PaperRow>
                            <PaperRow
                                label="Email"
                                field="replacement_email"
                                hint="Untuk kirim tanda tangan, tidak dicetak."
                                :error="errors.replacement_email"
                                ><input
                                    v-model="form.replacement_email"
                                    v-bind="describe('replacement_email')"
                                    type="email"
                                    maxlength="255"
                                    :class="input('replacement_email')"
                            /></PaperRow>
                        </div>
                    </div>
                </div>

                <div class="mt-8 overflow-hidden rounded-xl border border-neutral-300">
                    <table class="w-full table-fixed text-sm">
                        <thead class="bg-neutral-100 text-xs font-bold tracking-wide text-neutral-700">
                            <tr>
                                <th scope="col" class="px-3 py-2.5 text-left">URAIAN PEKERJAAN</th>
                                <th scope="col" class="w-36 border-l border-neutral-300 px-3 py-2.5 text-left sm:w-48">
                                    JATUH TEMPO
                                </th>
                            </tr>
                        </thead>
                        <tbody>
                            <tr
                                v-for="(task, i) in tasks"
                                :key="i"
                                class="border-t border-dashed border-neutral-300 align-top"
                            >
                                <td>
                                    <input
                                        v-model="task.description"
                                        v-bind="describe(`task-${i}-description`)"
                                        :aria-label="`Uraian pekerjaan baris ${i + 1}`"
                                        maxlength="1000"
                                        :class="cell(`task-${i}-description`)"
                                    />
                                    <p
                                        v-if="errors[`task-${i}-description`]"
                                        :id="`e-task-${i}-description`"
                                        class="px-3 pb-1.5 text-xs font-medium text-red-700"
                                    >
                                        {{ errors[`task-${i}-description`] }}
                                    </p>
                                </td>
                                <td class="border-l border-neutral-300">
                                    <DateInput
                                        variant="plain"
                                        v-model="task.due_date"
                                        v-bind="{
                                            ...describe(`task-${i}-due_date`),
                                            'aria-label': `Jatuh tempo baris ${i + 1}`,
                                        }"
                                        :class="cell(`task-${i}-due_date`)"
                                    />
                                    <p
                                        v-if="errors[`task-${i}-due_date`]"
                                        :id="`e-task-${i}-due_date`"
                                        class="px-3 pb-1.5 text-xs font-medium text-red-700"
                                    >
                                        {{ errors[`task-${i}-due_date`] }}
                                    </p>
                                </td>
                            </tr>
                        </tbody>
                    </table>
                </div>

                <div class="mt-8 grid grid-cols-2 gap-3 lg:grid-cols-4">
                    <div v-for="box in handoverSigns" :key="box.title" :class="signBox">
                        <span class="text-xs font-semibold text-neutral-700">{{ box.title }}</span>
                        <span :class="[signName, 'text-neutral-900']">{{ box.name || '\u00a0' }}</span>
                    </div>
                </div>
                <p class="mt-8 text-right text-xs text-neutral-500">Halaman 2 dari 2</p>
            </section>

            <div
                class="sticky bottom-4 z-10 mx-auto flex w-full max-w-4xl items-center justify-end gap-2 rounded-full bg-white p-2 shadow-lg ring-1 ring-zinc-950/5 dark:bg-zinc-800 dark:ring-white/10"
            >
                <Link
                    :href="leave ? `/leave/${leave.id}` : '/leave'"
                    class="inline-flex min-h-11 items-center rounded-full px-5 text-sm font-medium text-zinc-700 transition-colors hover:bg-zinc-100 focus-visible:ring-2 focus-visible:ring-indigo-600 focus-visible:outline-none dark:text-zinc-300 dark:hover:bg-zinc-700"
                >
                    Batal
                </Link>
                <button
                    type="submit"
                    :disabled="saving"
                    class="min-h-11 rounded-full bg-indigo-600 px-6 text-sm font-semibold text-white transition-colors hover:bg-indigo-700 focus-visible:ring-2 focus-visible:ring-indigo-600 focus-visible:ring-offset-2 focus-visible:outline-none disabled:opacity-50"
                >
                    {{ saving ? 'Menyimpan…' : 'Simpan Draf' }}
                </button>
            </div>
        </form>
    </div>
</template>
