import DOMPurify from 'dompurify';
import { marked } from 'marked';

marked.setOptions({ gfm: true, breaks: true });

// Links in task descriptions always leave the app in a new tab without leaking the opener.
DOMPurify.addHook('afterSanitizeAttributes', (node) => {
    if (node.tagName === 'A' && node.getAttribute('href')) {
        node.setAttribute('target', '_blank');
        node.setAttribute('rel', 'noopener noreferrer');
    }

    // Only the read-only task-list checkboxes GFM produces may stay; any other input is dropped.
    if (node.tagName === 'INPUT') {
        if (node.getAttribute('type') === 'checkbox') node.setAttribute('disabled', '');
        else node.remove();
    }
});

const SANITIZE = {
    USE_PROFILES: { html: true },
    FORBID_TAGS: ['style', 'form', 'button', 'textarea', 'select'],
    FORBID_ATTR: ['style'],
};

/** Markdown (GFM) to sanitized HTML, safe for v-html. Empty input yields an empty string. */
export function renderMarkdown(source: string | null | undefined): string {
    if (!source) return '';
    const html = marked.parse(source, { async: false });
    return DOMPurify.sanitize(html, SANITIZE);
}
