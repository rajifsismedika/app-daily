export type Theme = 'light' | 'dark';

export const THEME_STORAGE_KEY = 'theme';

export function storedTheme(): Theme {
    if (typeof localStorage === 'undefined') {
        return 'light';
    }

    return localStorage.getItem(THEME_STORAGE_KEY) === 'dark' ? 'dark' : 'light';
}

export function applyTheme(theme: Theme): void {
    if (typeof document === 'undefined') {
        return;
    }

    document.documentElement.classList.toggle('dark', theme === 'dark');
}

export function persistTheme(theme: Theme): void {
    if (typeof localStorage === 'undefined') {
        return;
    }

    localStorage.setItem(THEME_STORAGE_KEY, theme);
}
