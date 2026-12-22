import '../css/app.css';
import { createInertiaApp, router } from '@inertiajs/vue3';

import AppLayout from '@/layouts/AppLayout.vue';
import { applyTheme, storedTheme } from '@/theme';

applyTheme(storedTheme());

const pagesWithoutLayout = new Set(['Auth/Login', 'Error', 'Welcome']);

void createInertiaApp({
    serverHead: true,
    layout: (name) => (pagesWithoutLayout.has(name) ? null : AppLayout),
    progress: {
        color: '#F53003',
    },
});

if (import.meta.env.DEV && typeof document !== 'undefined') {
    document.addEventListener('laravel:restarted', (event) => {
        event.preventDefault();
        router.reload();
    });
}
