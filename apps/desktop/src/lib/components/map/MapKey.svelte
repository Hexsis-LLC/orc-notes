<!-- The map's key: what each state's glyph means, and how to read the map. -->
<script lang="ts">
	import Icon from '../Icon.svelte';
	import StatusGlyph from '../StatusGlyph.svelte';
	import { stateLabels, type CardState } from './layout';

	const states: CardState[] = ['you', 'in_progress', 'waiting', 'ready', 'blocked', 'done'];
</script>

<aside class="key" aria-labelledby="map-key">
	<h2 id="map-key">Key</h2>
	<ul>
		{#each states as state (state)}
			<li class={state}><StatusGlyph {state} /><span>{stateLabels[state]}</span></li>
		{/each}
		<li><Icon name="fog" /><span>Fog item</span></li>
	</ul>
	<p>
		Columns follow “blocked by” depth. Point at or focus a card to light its chain. Cards with
		<Icon name="map" /> open their own map.
	</p>
	<p>Scroll or drag to pan. Pinch, or scroll with Command held, to zoom.</p>
</aside>

<style>
	.key {
		width: 264px;
		padding: var(--space-4);
		background: var(--raise);
		border: 1px solid var(--line);
		border-radius: var(--radius-card);
	}
	h2 {
		margin: 0 0 var(--space-3);
		font: 600 13px/20px var(--font-ui);
	}
	ul {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		grid-template-columns: 1fr 1fr;
		gap: var(--space-2) var(--space-3);
	}
	li {
		display: flex;
		align-items: center;
		gap: var(--space-2);
		font: var(--type-meta);
		color: var(--text-2);
	}
	li :global(.icon) {
		color: var(--text-3);
	}
	.you {
		color: var(--accent);
	}
	p {
		margin: var(--space-3) 0 0;
		padding-top: var(--space-3);
		border-top: 1px solid var(--line);
		font: var(--type-meta);
		color: var(--text-3);
	}
	p + p {
		margin-top: var(--space-2);
		padding-top: 0;
		border-top: 0;
	}
	p :global(.icon) {
		vertical-align: -3px;
	}
</style>
