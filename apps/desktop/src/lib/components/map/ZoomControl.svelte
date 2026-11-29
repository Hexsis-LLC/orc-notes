<!--
	The map's zoom control (FR-032): the zoom as a percentage, zoom out and
	zoom in, and fitting the whole map or going back to 100%.
-->
<script lang="ts">
	import Icon from '../Icon.svelte';
	import { shortcutText } from '../shortcut';
	import { MAX_ZOOM, MIN_ZOOM } from './camera';

	let {
		zoom,
		onzoomout,
		onzoomin,
		onfit,
		onreset
	}: {
		zoom: number;
		onzoomout: () => void;
		onzoomin: () => void;
		onfit: () => void;
		onreset: () => void;
	} = $props();

	let percent = $derived(`${Math.round(zoom * 100)}%`);
</script>

<div class="zoom" role="toolbar" aria-label="Zoom">
	<button
		type="button"
		aria-label="Zoom out"
		title="Zoom out {shortcutText('Cmd+-')}"
		disabled={zoom <= MIN_ZOOM}
		onclick={onzoomout}
	>
		<Icon name="minus" />
	</button>
	<output aria-label="Zoom level">{percent}</output>
	<button
		type="button"
		aria-label="Zoom in"
		title="Zoom in {shortcutText('Cmd+=')}"
		disabled={zoom >= MAX_ZOOM}
		onclick={onzoomin}
	>
		<Icon name="plus" />
	</button>
	<span class="rule" aria-hidden="true"></span>
	<button
		type="button"
		class="text"
		aria-label="Fit the map"
		title="Fit the map {shortcutText('Shift+1')}"
		onclick={onfit}
	>
		Fit
	</button>
	<button
		type="button"
		class="text"
		aria-label="Zoom to 100%"
		title="Zoom to 100% {shortcutText('Cmd+0')}"
		onclick={onreset}
	>
		100%
	</button>
</div>

<style>
	.zoom {
		display: flex;
		align-items: center;
		height: var(--control);
		padding: 0 var(--space-1);
		background: var(--raise);
		border: 1px solid var(--line);
		border-radius: var(--radius-card);
		color: var(--text-2);
		font: var(--type-meta);
	}
	button {
		display: inline-flex;
		align-items: center;
		justify-content: center;
		height: 20px;
		min-width: 20px;
		padding: 0;
		border: 0;
		border-radius: 4px;
		background: none;
		color: inherit;
		font: inherit;
		cursor: pointer;
	}
	button.text {
		padding: 0 var(--space-1);
	}
	button:hover:not(:disabled) {
		background: var(--hover);
		color: var(--text);
	}
	button:disabled {
		color: var(--line-2);
		cursor: default;
	}
	button:focus-visible {
		outline: 2px solid var(--accent);
		outline-offset: 1px;
	}
	output {
		width: 40px;
		text-align: center;
		font-variant-numeric: tabular-nums;
		color: var(--text);
	}
	.rule {
		width: 1px;
		height: 16px;
		margin: 0 var(--space-1);
		background: var(--line);
	}
</style>
