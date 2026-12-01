<!--
	The top toolbar of the main column: the breadcrumb on the left and the
	view's actions on the right, on the 24 px gutter, as tall as macOS's
	unified toolbar band (52 px), so its contents centre on the traffic lights. With no title bar, it drags the window and a double
	click zooms it, as a Mac title bar does; its links and buttons still click.
-->
<script lang="ts">
	import type { Snippet } from 'svelte';

	let { back, crumbs, actions }: { back?: Snippet; crumbs?: Snippet; actions?: Snippet } = $props();
</script>

<header class="top" data-tauri-drag-region="deep">
	{#if back}{@render back()}{/if}
	<nav class="crumbs" aria-label="Breadcrumb">
		{#if crumbs}{@render crumbs()}{/if}
	</nav>
	{#if actions}{@render actions()}{/if}
</header>

<style>
	.top {
		height: var(--titlebar);
		flex: none;
		display: flex;
		align-items: center;
		gap: var(--space-3);
		padding: 0 var(--gutter) 0 var(--toolbar-start);
		border-bottom: 1px solid var(--line);
	}
	.crumbs {
		flex: 1;
		min-width: 0;
		display: flex;
		align-items: center;
		gap: var(--space-1);
	}
</style>
