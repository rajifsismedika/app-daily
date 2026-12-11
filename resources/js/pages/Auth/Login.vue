<script setup lang="ts">
import { Form, usePage } from '@inertiajs/vue3';

const page = usePage();
</script>

<template>
    <div class="flex min-h-screen items-center justify-center bg-zinc-50 p-6 dark:bg-zinc-950">
        <Form
            #default="{ errors, processing }"
            action="/login"
            method="post"
            :reset-on-error="['password']"
            class="w-full max-w-sm rounded-lg border border-zinc-200 bg-white p-6 shadow-sm dark:border-zinc-800 dark:bg-zinc-900"
        >
            <h1 class="mb-1 text-lg font-semibold text-zinc-900 dark:text-zinc-100">KPI Tim Developer</h1>
            <p class="mb-5 text-sm text-zinc-500 dark:text-zinc-400">Masuk dengan akun TaskMgr.</p>

            <p
                v-if="page.props.error"
                class="mb-4 rounded border border-red-200 bg-red-50 px-3 py-2 text-sm text-red-700 dark:border-red-900 dark:bg-red-950 dark:text-red-300"
            >
                {{ page.props.error }}
            </p>

            <label class="mb-3 block text-sm">
                <span class="mb-1 block font-medium text-zinc-700 dark:text-zinc-300">Username</span>
                <input
                    type="text"
                    name="username"
                    autofocus
                    autocomplete="username"
                    class="w-full rounded border border-zinc-300 px-3 py-2 text-sm dark:border-zinc-700 dark:bg-zinc-950 dark:text-zinc-100"
                />
                <span v-if="errors.username" class="mt-1 block text-xs text-red-600">{{ errors.username }}</span>
            </label>

            <label class="mb-4 block text-sm">
                <span class="mb-1 block font-medium text-zinc-700 dark:text-zinc-300">Password</span>
                <input
                    type="password"
                    name="password"
                    autocomplete="current-password"
                    class="w-full rounded border border-zinc-300 px-3 py-2 text-sm dark:border-zinc-700 dark:bg-zinc-950 dark:text-zinc-100"
                />
                <span v-if="errors.password" class="mt-1 block text-xs text-red-600">{{ errors.password }}</span>
            </label>

            <button
                type="submit"
                :disabled="processing"
                class="w-full rounded bg-zinc-900 px-3 py-2 text-sm font-medium text-white disabled:opacity-60 dark:bg-zinc-100 dark:text-zinc-900"
            >
                {{ processing ? 'Menghubungi TaskMgr…' : 'Masuk' }}
            </button>
        </Form>
    </div>
</template>
