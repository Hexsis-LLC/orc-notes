<!-- Markdown text rendered from its syntax tree (FR-013, NFR-003). -->
<script lang="ts">
	import MarkdownNode from './MarkdownNode.svelte';
	import { parseMarkdown } from './parse';

	let {
		source,
		writtenOn,
		class: className = '',
		headingLevel = 3
	}: {
		source: string;
		/** The other machine that wrote the text, by its global ID, or null for this one: where a link that names no machine opens. */
		writtenOn: string | null;
		class?: string;
		/** The HTML heading level a `#` heading takes, so the text's headings nest under the page's. */
		headingLevel?: number;
	} = $props();

	let tree = $derived(parseMarkdown(source));
</script>

<div class={['md', className]}>
	<MarkdownNode node={tree} top={headingLevel} {writtenOn} />
</div>

<style>
	.md {
		font: var(--type-note);
		color: var(--text);
		overflow-wrap: anywhere;
	}
	.md :global(:is(p, ul, ol, blockquote, pre, .table, hr)) {
		margin: 0 0 var(--space-3);
	}
	.md :global(:is(p, ul, ol, blockquote, pre, .table):last-child) {
		margin-bottom: 0;
	}
	.md :global(.h) {
		margin: var(--space-5) 0 var(--space-2);
		font: 600 14px/22px var(--font-ui);
	}
	.md :global(.h1) {
		font: 600 16px/24px var(--font-ui);
	}
	.md :global(.h:first-child) {
		margin-top: 0;
	}
	.md :global(:is(ul, ol)) {
		padding-left: var(--space-5);
	}
	.md :global(li + li) {
		margin-top: var(--space-1);
	}
	.md :global(li::marker) {
		color: var(--text-3);
	}
	.md :global(ul.tasks) {
		list-style: none;
		padding-left: 0;
	}
	.md :global(li.task) {
		display: flex;
		align-items: baseline;
		gap: var(--space-2);
	}
	.md :global(input[type='checkbox']) {
		margin: 0;
		accent-color: var(--text-2);
	}
	.md :global(a) {
		color: var(--text);
		text-decoration: underline;
		text-decoration-color: var(--line-2);
		text-underline-offset: 3px;
	}
	.md :global(a:hover) {
		text-decoration-color: var(--text-2);
	}
	.md :global(code) {
		font: 400 12px/16px var(--font-mono);
		background: var(--hover);
		padding: 2px var(--space-1);
		border-radius: 4px;
	}
	.md :global(pre) {
		padding: var(--space-3);
		background: var(--side);
		border: 1px solid var(--line);
		border-radius: var(--radius-control);
		overflow-x: auto;
	}
	.md :global(pre code) {
		background: none;
		padding: 0;
	}
	.md :global(blockquote) {
		padding: 0 var(--space-3);
		border: 1px solid var(--line);
		border-radius: var(--radius-control);
		color: var(--text-2);
	}
	.md :global(.table) {
		overflow-x: auto;
	}
	.md :global(table) {
		border-collapse: collapse;
		font: var(--type-base);
	}
	.md :global(:is(th, td)) {
		padding: 6px var(--space-3) 6px 0;
		border-bottom: 1px solid var(--line);
		text-align: left;
	}
	.md :global(th) {
		font: 500 12px/16px var(--font-ui);
		color: var(--text-3);
	}
	.md :global(hr) {
		border: 0;
		border-top: 1px solid var(--line);
	}
	.md :global(.html) {
		font: 400 12px/16px var(--font-mono);
		color: var(--text-2);
	}
</style>
