import '@inertiajs/core';

export interface AuthUser {
    id: number;
    name: string;
    level: string;
    taskmgrUsername: string | null;
}

export interface CanProps {
    permissions: string[];
    roles: string[];
}

declare module '@inertiajs/core' {
    export interface InertiaConfig {
        sharedPageProps: {
            name: string;
            auth: AuthUser | null;
            limitedMode: boolean;
            can: CanProps;
            status: string | null;
            error: string | null;
        };
    }
}
