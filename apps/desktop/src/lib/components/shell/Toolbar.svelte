<!--
	The top toolbar of the main column: the breadcrumb on the left and the
	view's actions on the right, on the 24 px gutter, as tall as macOS's
	unified toolbar band (52 px), so its contents centre on the traffic lights. With no title bar, it drags the window and a double
	click zooms it, as a Mac title bar does; its links and buttons still click.
-->
<script lang="ts">
	import type { Snippet } from 'svelte';
	import { shareToolbarRoom } from './toolbar-room';

	let {
		back,
		crumbs,
		actions
	}: {
		back?: Snippet;
		/** The breadcrumb, given the width it has, so it folds to fit. */
		crumbs?: Snippet<[number]>;
		actions?: Snippet;
	} = $props();

	let width = $state(Infinity);
	// Its own content width, for the controls inside it (toolbar-room.ts).
	let room = $state<DOMRectReadOnly>();
	shareToolbarRoom({
		get width() {
			return room?.width ?? Infinity;
		}
	});
</script>

<header class="top" data-tauri-drag-region="deep" bind:contentRect={room}>
	{#if back}{@render back()}{/if}
	<nav class="crumbs" aria-label="Breadcrumb" bind:clientWidth={width}>
		{#if crumbs}{@render crumbs(width)}{/if}
	</nav>
	{#if actions}{@render actions()}{/if}
</header>

<style>
	/* A container, so its controls give up their hints and labels as it
	   narrows, and the breadcrumb keeps its room (FR-009). */
	.top {
		container: toolbar / inline-size;
		height: var(--titlebar);
		flex: none;
		display: flex;
		align-items: center;
		gap: var(--space-3);
		/* The top pixel balances the bottom rule, so the controls centre on
		   the band's centre line, where macOS centres the traffic lights. */
		padding: 1px var(--gutter) 0 var(--toolbar-start);
		border-bottom: 1px solid var(--line);
	}
	/* A phone-width window tightens the toolbar's gaps to the scale's 8. */
	@media (max-width: 479.98px) {
		.top {
			gap: var(--space-2);
		}
	}
	/* A 360 px window tightens them to 4, so every control stays and the
	   breadcrumb keeps room for the current crumb. */
	@media (max-width: 399.98px) {
		.top {
			gap: var(--space-1);
		}
	}
	.crumbs {
		flex: 1;
		min-width: 0;
		display: flex;
		align-items: center;
		gap: var(--space-1);
	}
</style>
