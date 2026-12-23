/**
 * Splits plain text into text and URL segments so descriptions can render links without v-html.
 * Only http(s) URLs become links; trailing sentence punctuation is not part of the link.
 */

export interface TextSegment {
    type: 'text' | 'link';
    text: string;
    href?: string;
}

const URL_PATTERN = /https?:\/\/[^\s<>"']+/g;
const TRAILING = /[.,;:!?)\]]+$/;

export function linkify(text: string): TextSegment[] {
    const segments: TextSegment[] = [];
    let last = 0;

    for (const match of text.matchAll(URL_PATTERN)) {
        const start = match.index ?? 0;
        let url = match[0];
        const trailing = url.match(TRAILING);
        if (trailing) url = url.slice(0, -trailing[0].length);

        if (start > last) segments.push({ type: 'text', text: text.slice(last, start) });
        segments.push({ type: 'link', text: url, href: url });
        last = start + url.length;
    }

    if (last < text.length) segments.push({ type: 'text', text: text.slice(last) });

    return segments.length > 0 ? segments : [{ type: 'text', text }];
}
