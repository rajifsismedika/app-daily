// For tools that type-check .ts files without the Vue language plugin (vp check). vue-tsc resolves the real SFC types.
declare module '*.vue' {
    import type { DefineComponent } from 'vue';

    const component: DefineComponent;
    export default component;
}
