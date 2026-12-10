import { Head, useForm } from '@inertiajs/react';
import type { FormEvent } from 'react';

interface Props {
    error?: string | null;
    errors?: Record<string, string>;
}

export default function Login({ error, errors = {} }: Props) {
    const { data, setData, post, processing } = useForm({ username: '', password: '' });

    const submit = (event: FormEvent) => {
        event.preventDefault();
        post('/login');
    };

    return (
        <>
            <Head title="Masuk" />

            <div className="flex min-h-screen items-center justify-center bg-zinc-50 p-6 dark:bg-zinc-950">
                <form
                    onSubmit={submit}
                    className="w-full max-w-sm rounded-lg border border-zinc-200 bg-white p-6 shadow-sm dark:border-zinc-800 dark:bg-zinc-900"
                >
                    <h1 className="mb-1 text-lg font-semibold text-zinc-900 dark:text-zinc-100">KPI Tim Developer</h1>
                    <p className="mb-5 text-sm text-zinc-500 dark:text-zinc-400">Masuk dengan akun TaskMgr.</p>

                    {error && (
                        <p className="mb-4 rounded border border-red-200 bg-red-50 px-3 py-2 text-sm text-red-700 dark:border-red-900 dark:bg-red-950 dark:text-red-300">
                            {error}
                        </p>
                    )}

                    <label className="mb-3 block text-sm">
                        <span className="mb-1 block font-medium text-zinc-700 dark:text-zinc-300">Username</span>
                        <input
                            type="text"
                            value={data.username}
                            autoFocus
                            autoComplete="username"
                            onChange={(event) => setData('username', event.target.value)}
                            className="w-full rounded border border-zinc-300 px-3 py-2 text-sm dark:border-zinc-700 dark:bg-zinc-950 dark:text-zinc-100"
                        />
                        {errors.username && <span className="mt-1 block text-xs text-red-600">{errors.username}</span>}
                    </label>

                    <label className="mb-4 block text-sm">
                        <span className="mb-1 block font-medium text-zinc-700 dark:text-zinc-300">Password</span>
                        <input
                            type="password"
                            value={data.password}
                            autoComplete="current-password"
                            onChange={(event) => setData('password', event.target.value)}
                            className="w-full rounded border border-zinc-300 px-3 py-2 text-sm dark:border-zinc-700 dark:bg-zinc-950 dark:text-zinc-100"
                        />
                        {errors.password && <span className="mt-1 block text-xs text-red-600">{errors.password}</span>}
                    </label>

                    <button
                        type="submit"
                        disabled={processing}
                        className="w-full rounded bg-zinc-900 px-3 py-2 text-sm font-medium text-white disabled:opacity-60 dark:bg-zinc-100 dark:text-zinc-900"
                    >
                        {processing ? 'Menghubungi TaskMgr…' : 'Masuk'}
                    </button>
                </form>
            </div>
        </>
    );
}
