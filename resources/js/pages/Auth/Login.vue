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
            class="ui-card w-full max-w-sm p-6"
        >
            <h1 class="mb-1 text-lg font-semibold text-zinc-900 dark:text-zinc-100">KPI Tim Developer</h1>
            <p class="mb-5 text-sm text-zinc-500 dark:text-zinc-400">Masuk dengan akun TaskMgr.</p>

            <p
                v-if="page.props.error"
                class="mb-4 rounded-xl border border-red-200 bg-red-50 px-3 py-2 text-sm text-red-700 dark:border-red-900 dark:bg-red-950 dark:text-red-300"
            >
                {{ page.props.error }}
            </p>

            <label class="mb-3 block text-sm">
                <span class="mb-1 block font-medium text-zinc-700 dark:text-zinc-300">Username</span>
                <input type="text" name="username" autofocus autocomplete="username" class="ui-field w-full" />
                <span v-if="errors.username" class="mt-1 block text-xs text-red-600">{{ errors.username }}</span>
            </label>

            <label class="mb-4 block text-sm">
                <span class="mb-1 block font-medium text-zinc-700 dark:text-zinc-300">Password</span>
                <input type="password" name="password" autocomplete="current-password" class="ui-field w-full" />
                <span v-if="errors.password" class="mt-1 block text-xs text-red-600">{{ errors.password }}</span>
            </label>

            <button type="submit" :disabled="processing" class="ui-btn ui-btn-primary w-full">
                {{ processing ? 'Menghubungi TaskMgr…' : 'Masuk' }}
            </button>
        </Form>
    </div>
</template>
