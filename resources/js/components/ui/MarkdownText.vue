<script setup lang="ts">
import { computed } from 'vue';
import { renderMarkdown } from './markdown';

const props = defineProps<{ source: string | null | undefined }>();
// `html` is sanitized by DOMPurify in renderMarkdown, so v-html below is safe.
const html = computed(() => renderMarkdown(props.source));
</script>

<template>
    <div class="markdown-body" v-html="html"></div>
</template>

<style scoped>
.markdown-body {
    overflow-wrap: anywhere;
    line-height: 1.55;
}
.markdown-body :deep(> :first-child) {
    margin-top: 0;
}
.markdown-body :deep(> :last-child) {
    margin-bottom: 0;
}
.markdown-body :deep(p),
.markdown-body :deep(ul),
.markdown-body :deep(ol),
.markdown-body :deep(pre),
.markdown-body :deep(blockquote),
.markdown-body :deep(table) {
    margin: 0.5em 0;
}
.markdown-body :deep(h1),
.markdown-body :deep(h2),
.markdown-body :deep(h3),
.markdown-body :deep(h4) {
    margin: 0.9em 0 0.3em;
    font-weight: 600;
    line-height: 1.3;
}
.markdown-body :deep(h1) {
    font-size: 1.2em;
}
.markdown-body :deep(h2) {
    font-size: 1.1em;
}
.markdown-body :deep(h3),
.markdown-body :deep(h4) {
    font-size: 1em;
}
.markdown-body :deep(ul) {
    list-style: disc;
    padding-left: 1.4em;
}
.markdown-body :deep(ol) {
    list-style: decimal;
    padding-left: 1.4em;
}
.markdown-body :deep(li > ul),
.markdown-body :deep(li > ol) {
    margin: 0.15em 0;
}
.markdown-body :deep(a) {
    color: rgb(79 70 229);
    text-decoration: underline;
}
.markdown-body :deep(code) {
    border-radius: 0.25rem;
    background: rgb(244 244 245);
    padding: 0.1em 0.35em;
    font-size: 0.9em;
}
.markdown-body :deep(pre) {
    overflow-x: auto;
    border-radius: 0.375rem;
    background: rgb(244 244 245);
    padding: 0.6em 0.8em;
}
.markdown-body :deep(pre code) {
    background: transparent;
    padding: 0;
}
.markdown-body :deep(blockquote) {
    border-left: 3px solid rgb(212 212 216);
    padding-left: 0.8em;
    color: rgb(113 113 122);
}
.markdown-body :deep(table) {
    border-collapse: collapse;
}
.markdown-body :deep(th),
.markdown-body :deep(td) {
    border: 1px solid rgb(212 212 216);
    padding: 0.2em 0.5em;
}
.markdown-body :deep(hr) {
    margin: 0.8em 0;
    border-color: rgb(212 212 216);
}
.markdown-body :deep(input[type='checkbox']) {
    margin-right: 0.4em;
}

:global(.dark) .markdown-body :deep(a) {
    color: rgb(129 140 248);
}
:global(.dark) .markdown-body :deep(code),
:global(.dark) .markdown-body :deep(pre) {
    background: rgb(39 39 42);
}
:global(.dark) .markdown-body :deep(blockquote) {
    border-left-color: rgb(63 63 70);
    color: rgb(161 161 170);
}
:global(.dark) .markdown-body :deep(th),
:global(.dark) .markdown-body :deep(td),
:global(.dark) .markdown-body :deep(hr) {
    border-color: rgb(63 63 70);
}
</style>
