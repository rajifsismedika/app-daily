import { Head, router } from '@inertiajs/react';

interface Props {
    auth?: {
        id: number;
        name: string;
        level: string;
        taskmgrUsername?: string | null;
    } | null;
    limitedMode?: boolean;
    error?: string | null;
}

const modules = ['Plan', 'Worklog', 'Catatan', 'Support', 'Laporan', 'Karyawan', 'Periode'];

export default function Home({ auth, limitedMode = false, error }: Props) {
    return (
        <>
            <Head title="Beranda" />

            <div className="min-h-screen bg-zinc-50 dark:bg-zinc-950">
                {limitedMode && (
                    <div className="bg-amber-100 px-4 py-2 text-center text-sm text-amber-900">
                        TaskMgr tidak bisa dihubungi. Anda masuk dengan kredensial tersimpan — data task dan pengiriman
                        worklog akan menyusul saat layanan pulih.
                    </div>
                )}

                <header className="flex items-center justify-between border-b border-zinc-200 bg-white px-6 py-3 dark:border-zinc-800 dark:bg-zinc-900">
                    <div>
                        <h1 className="text-base font-semibold text-zinc-900 dark:text-zinc-100">KPI Tim Developer</h1>
                        <p className="text-xs text-zinc-500 dark:text-zinc-400">
                            {auth ? `${auth.name} · ${auth.level}` : 'Belum masuk'}
                        </p>
                    </div>

                    <button
                        type="button"
                        onClick={() => router.post('/logout')}
                        className="rounded border border-zinc-300 px-3 py-1.5 text-sm text-zinc-700 dark:border-zinc-700 dark:text-zinc-300"
                    >
                        Keluar
                    </button>
                </header>

                <main className="mx-auto max-w-4xl px-6 py-8">
                    {error && (
                        <p className="mb-4 rounded border border-red-200 bg-red-50 px-3 py-2 text-sm text-red-700">{error}</p>
                    )}

                    <p className="mb-4 text-sm text-zinc-600 dark:text-zinc-400">
                        Jalur harian belum dibangun. Modul di bawah ini menandai kerangka S0 — masing-masing diisi pada slice
                        berikutnya.
                    </p>

                    <ul className="grid gap-3 sm:grid-cols-2">
                        {modules.map((module) => (
                            <li
                                key={module}
                                className="rounded border border-dashed border-zinc-300 bg-white px-4 py-3 text-sm text-zinc-500 dark:border-zinc-800 dark:bg-zinc-900 dark:text-zinc-400"
                            >
                                {module}
                            </li>
                        ))}
                    </ul>
                </main>
            </div>
        </>
    );
}
