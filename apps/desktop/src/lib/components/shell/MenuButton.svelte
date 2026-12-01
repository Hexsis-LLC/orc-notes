<!--
	The Menu button (desktop-layout-linux FR-004, FR-006): while the sidebar is
	a drawer, it leads the toolbar and opens the drawer, and the drawer's own
	copy, in the same place, closes it. It carries the sidebar's Waiting on you
	badge, or its "?" when that couldn't be read, so what waits on you still
	shows with the sidebar away.
-->
<script lang="ts">
	import Icon from '../Icon.svelte';

	let {
		place,
		open,
		waitingCount = 0,
		waitingError = null,
		onclick
	}: {
		/** Which copy this is: the toolbar's opens the drawer, the drawer's closes it. */
		place: 'toolbar' | 'drawer';
		open: boolean;
		waitingCount?: number;
		waitingError?: string | null;
		onclick: () => void;
	} = $props();

	let label = $derived(
		waitingError
			? "Menu, couldn't read what's waiting on you"
			: waitingCount > 0
				? `Menu, ${waitingCount} waiting on you`
				: 'Menu'
	);
</script>

<button
	class="menu"
	type="button"
	data-menu-button={place}
	aria-label={label}
	aria-expanded={open}
	aria-controls="sidebar"
	title={open ? 'Hide the sidebar' : 'Show the sidebar'}
	{onclick}
>
	<Icon name="sidebar" />
	{#if waitingError}
		<span class="unknown">?</span>
	{:else if waitingCount > 0}
		<span class="badge">{waitingCount}</span>
	{/if}
</button>

<style>
	/* Its icon, not its box, starts on the toolbar's leading edge, as Back's does. */
	.menu {
		flex: none;
		display: inline-flex;
		align-items: center;
		gap: var(--space-1);
		height: var(--control);
		min-width: var(--control);
		margin-left: calc((var(--control) - 16px) / -2);
		padding: 0 calc((var(--control) - 16px) / 2);
		border: 0;
		border-radius: var(--radius-control);
		background: none;
		color: var(--text-2);
		cursor: pointer;
	}
	.menu:hover {
		background: var(--hover);
		color: var(--text);
	}
	.menu:focus-visible {
		outline: 2px solid var(--accent);
		outline-offset: 1px;
	}
	/* The sidebar's Waiting on you badge, as it draws it. */
	.badge {
		min-width: 20px;
		height: 20px;
		padding: 0 var(--space-1);
		border-radius: 10px;
		background: var(--accent);
		color: var(--accent-ink);
		font-weight: 600;
		line-height: 20px;
		text-align: center;
	}
	.unknown {
		font: var(--type-meta);
		color: var(--text-3);
	}
</style>
