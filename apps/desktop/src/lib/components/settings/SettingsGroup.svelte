<!--
	One group on the Settings screen (FR-036): a heading over a box of rows,
	as a macOS settings pane groups them.
-->
<script lang="ts">
	import type { Snippet } from 'svelte';

	let {
		id,
		title,
		children,
		footer
	}: { id: string; title: string; children: Snippet; footer?: Snippet } = $props();
</script>

<section aria-labelledby={id}>
	<!-- Focusable, not tabbable, so focus can land here when a row it held goes. -->
	<h2 {id} tabindex="-1">{title}</h2>
	<div class="group">{@render children()}</div>
	{#if footer}<div class="footer">{@render footer()}</div>{/if}
</section>

<style>
	h2 {
		margin: 0 0 var(--space-2);
		padding: 0 var(--space-4);
		font: 600 13px/20px var(--font-ui);
		color: var(--text-2);
	}
	/* A container, so its rows stack when it's narrow (FR-019). */
	.group {
		container: settings-group / inline-size;
		border: 1px solid var(--line);
		border-radius: var(--radius-card);
		background: var(--raise);
	}
	.footer {
		margin-top: var(--space-2);
		padding: 0 var(--space-4);
		font: var(--type-meta);
		color: var(--text-3);
		text-wrap: pretty;
	}
</style>
