import { onBeforeUnmount, ref } from 'vue';

/**
 * A native popover placed next to its anchor. The browser gives the top layer (so no parent can clip
 * it), Escape and click-outside; this only positions it.
 */
export function usePopover(matchWidth = false) {
    const anchor = ref<HTMLElement | null>(null);
    const panel = ref<HTMLElement | null>(null);
    const open = ref(false);
    // A press on the anchor closes the popover before `click` arrives; remember it was open.
    let pressedWhileOpen = false;

    function place() {
        const box = anchor.value?.getBoundingClientRect();
        const el = panel.value;
        if (!box || !el) return;
        if (matchWidth) el.style.minWidth = `${box.width}px`;
        const { offsetHeight: h, offsetWidth: w } = el;
        const fitsBelow = box.bottom + 6 + h <= window.innerHeight;
        const top =
            fitsBelow || box.top < h + 14 ? Math.min(box.bottom + 6, window.innerHeight - h - 8) : box.top - 6 - h;
        el.style.top = `${Math.max(8, top)}px`;
        el.style.left = `${Math.max(8, Math.min(box.left, window.innerWidth - w - 8))}px`;
    }

    function follow(on: boolean) {
        const change = on ? window.addEventListener : window.removeEventListener;
        change('scroll', place, true);
        change('resize', place);
    }

    function show() {
        if (open.value) return;
        panel.value?.showPopover();
        place();
    }

    function hide() {
        if (open.value) panel.value?.hidePopover();
    }

    function onPress() {
        pressedWhileOpen = open.value;
    }

    function toggle() {
        if (pressedWhileOpen) hide();
        else show();
        pressedWhileOpen = false;
    }

    function onBeforeToggle(event: Event) {
        open.value = (event as ToggleEvent).newState === 'open';
        follow(open.value);
    }

    onBeforeUnmount(() => follow(false));

    return { anchor, panel, open, show, hide, toggle, onPress, onBeforeToggle };
}

export const popoverClass =
    'fixed inset-auto m-0 rounded-2xl border-0 bg-white p-2 text-zinc-900 shadow-xl ring-1 ring-zinc-950/10 dark:bg-zinc-900 dark:text-zinc-100 dark:ring-white/15';
