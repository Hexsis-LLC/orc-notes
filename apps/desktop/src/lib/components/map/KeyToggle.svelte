<!--
	The map's key, behind a "Key" button beside the zoom control (FR-039):
	closed by default, opened and closed with the button, and closed with Esc
	or a click outside it. The choice is remembered on this machine.
-->
<script lang="ts">
	import { mapKey } from '$lib/prefs/preferences.svelte';
	import MapKey from './MapKey.svelte';

	let root: HTMLElement | undefined;
	const track = (element: HTMLElement) => {
		root = element;
	};

	function onwindowkeydown(event: KeyboardEvent) {
		if (event.key !== 'Escape' || !mapKey.show) return;
		event.preventDefault();
		mapKey.set(false);
		root?.querySelector<HTMLButtonElement>('.toggle')?.focus();
	}

	function onwindowpointerdown(event: PointerEvent) {
		if (mapKey.show && !root?.contains(event.target as Node | null)) mapKey.set(false);
	}
</script>

<svelte:window onkeydown={onwindowkeydown} onpointerdown={onwindowpointerdown} />

<div class="key-toggle" {@attach track}>
	{#if mapKey.show}
		<div class="panel" id="map-key-panel"><MapKey /></div>
	{/if}
	<button
		class="toggle"
		type="button"
		aria-expanded={mapKey.show}
		aria-controls="map-key-panel"
		title={mapKey.show ? 'Hide the key' : 'Show the key: what each state and mark means'}
		onclick={() => mapKey.set(!mapKey.show)}
	>
		Key
	</button>
</div>

<style>
	.key-toggle {
		position: relative;
		display: flex;
	}
	.toggle {
		height: var(--control);
		padding: 0 var(--space-3);
		border: 1px solid var(--line);
		border-radius: var(--radius-card);
		background: var(--raise);
		color: var(--text-2);
		font: var(--type-meta);
		cursor: pointer;
	}
	.toggle:hover,
	.toggle[aria-expanded='true'] {
		color: var(--text);
	}
	.toggle[aria-expanded='true'] {
		border-color: var(--line-2);
	}
	.toggle:focus-visible {
		outline: 2px solid var(--accent);
		outline-offset: 2px;
	}
	.panel {
		position: absolute;
		left: 0;
		bottom: calc(100% + var(--space-2));
		z-index: 10;
	}
</style>
