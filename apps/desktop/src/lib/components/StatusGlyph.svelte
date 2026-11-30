<!--
	A status glyph on a 16-unit grid. A state always shows with a word beside
	its glyph, so it never relies on colour alone (NFR-006); the glyph itself
	is hidden from assistive technology.
-->
<script lang="ts" module>
	export type GlyphState =
		'todo' | 'in_progress' | 'waiting' | 'you' | 'done' | 'blocked' | 'ready';
</script>

<script lang="ts">
	let { state }: { state: GlyphState } = $props();
</script>

<svg
	class="glyph {state}"
	viewBox="0 0 16 16"
	width="16"
	height="16"
	fill="none"
	stroke="currentColor"
	stroke-width="1.5"
	stroke-linecap="round"
	stroke-linejoin="round"
	aria-hidden="true"
>
	{#if state === 'done'}
		<circle cx="8" cy="8" r="5.25" fill="currentColor" />
		<path class="tick" d="m5.7 8.2 1.6 1.6 3-3.3" />
	{:else}
		<circle cx="8" cy="8" r="5.25" />
		{#if state === 'you'}
			<circle cx="8" cy="8" r="2.4" fill="currentColor" stroke="none" />
		{:else if state === 'in_progress'}
			<path d="M8 4.5a3.5 3.5 0 0 1 0 7z" fill="currentColor" stroke="none" />
		{:else if state === 'waiting'}
			<path d="M8 5.6V8l1.7 1.2" />
		{:else if state === 'blocked'}
			<path d="m4.4 11.6 7.2-7.2" />
		{:else if state === 'ready'}
			<path d="M7 5.9v4.2L10.2 8z" fill="currentColor" stroke="none" />
		{/if}
	{/if}
</svg>

<style>
	.glyph {
		flex: none;
	}
	.tick {
		stroke: var(--bg);
	}
	.todo,
	.done,
	.blocked {
		color: var(--text-3);
	}
	.in_progress,
	.waiting {
		color: var(--text-2);
	}
	.ready {
		color: var(--text);
	}
	.you {
		color: var(--accent);
	}
</style>
