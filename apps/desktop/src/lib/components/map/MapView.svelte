<!--
	The map's canvas (FR-006, FR-026): cards placed by the layout model, Bézier
	arrows along "blocked by" links, and fog cards. Pointing at or focusing a
	card lights its whole chain; cards take focus in column order. Cards that
	don't match the filters are dimmed and keep their places (FR-009). In a
	narrow window the same cards show as a list.
-->
<script lang="ts">
	import { resolve } from '$app/paths';
	import Icon from '../Icon.svelte';
	import StatusGlyph from '../StatusGlyph.svelte';
	import MapCardView from './MapCard.svelte';
	import { chainOf, geometry, stateLabels, type FogCard, type MapLayout } from './layout';

	let {
		layout,
		workspace,
		label,
		matches = null
	}: {
		layout: MapLayout;
		workspace: string;
		label: string;
		/** The entries that match the filters, or null when nothing is filtered. */
		matches?: Set<string> | null;
	} = $props();

	/** The padding around the cards: the 24 px gutter, and 16 px above. */
	const pad = { x: 24, y: 16 };
	/** Narrower than this, the map shows as a list. */
	const narrowBelow = 640;

	let active = $state<string | null>(null);
	let width = $state(0);
	let chain = $derived(active && layout.cards[active] ? chainOf(layout, active) : null);
	let narrow = $derived(width > 0 && width < narrowBelow);

	function activate(id: string) {
		active = id;
	}
	function deactivate(id: string) {
		if (active === id) active = null;
	}

	function arrow(from: string, to: string): string {
		const a = layout.cards[from];
		const b = layout.cards[to];
		const x1 = a.x + a.width + pad.x;
		const y1 = a.y + a.height / 2 + pad.y;
		const x2 = b.x + pad.x - 2;
		const y2 = b.y + b.height / 2 + pad.y;
		const mid = (x1 + x2) / 2;
		return `M${x1} ${y1} C${mid} ${y1} ${mid} ${y2} ${x2} ${y2}`;
	}

	function tether(fog: FogCard): string {
		const card = layout.cards[fog.beside!];
		const y = card.y + Math.min(card.height, geometry.cardHeight) / 2 + pad.y;
		const x1 = card.x + card.width + pad.x;
		const x2 = fog.x + pad.x;
		const y2 = fog.y + fog.height / 2 + pad.y;
		return y === y2 ? `M${x1} ${y} H${x2}` : `M${x1} ${y} H${x1 + 16} V${y2} H${x2}`;
	}

	/**
	 * The entry a fog card names: the card it sits beside, or the entry it
	 * still names at the end of its lane, such as a deleted one or one that
	 * moved to another session.
	 */
	function named(fog: FogCard): string | null {
		return fog.beside ?? fog.item.entry;
	}

	let tethered = $derived(layout.lanes.flatMap((lane) => lane.fog.filter((f) => f.beside)));
</script>

<div class={['frame', { narrow }]} bind:clientWidth={width}>
	{#if narrow}
		<div class="list" role="region" aria-label={label}>
			{#each layout.lanes as lane, i (lane.session ?? i)}
				<section aria-label={lane.session ? `Session ${lane.session}` : undefined}>
					{#if lane.session}<h2 class="lane-head">{lane.session}</h2>{/if}
					<ol>
						{#each lane.cards as card (card.id)}
							<li class={[card.state, { dimmed: matches && !matches.has(card.id) }]}>
								<span class="id">{card.id}</span>
								<StatusGlyph state={card.state} />
								<a
									href={card.drills
										? resolve('/w/[workspace]/map/entry/[entry]', { workspace, entry: card.id })
										: resolve('/w/[workspace]/entry/[entry]', { workspace, entry: card.id })}
								>
									{card.title}
								</a>
								<span class="meta">
									{stateLabels[card.state]}{card.blockedBy.length || card.outside.length
										? ` · after ${[...card.blockedBy, ...card.outside].join(', ')}`
										: ''}{card.children
										? ` · ${card.children} ${card.children === 1 ? 'child' : 'children'}`
										: ''}{card.fog ? ` · ${card.fog} fog` : ''}
								</span>
							</li>
						{/each}
						{#each lane.fog as fog (fog.item.id)}
							<li class={['fog', { dismissed: fog.dismissed }]}>
								<span class="id">{fog.item.id}</span>
								<Icon name="fog" />
								<span class="text">{fog.item.title}</span>
								<span class="meta">
									{fog.dismissed
										? `Dismissed: ${fog.item.reason ?? 'no reason given'}`
										: 'Fog'}{named(fog) ? ` · on ${named(fog)}` : ''}
								</span>
							</li>
						{/each}
					</ol>
				</section>
			{/each}
		</div>
	{:else}
		<div
			class="map"
			role="region"
			aria-label={label}
			style:width="{layout.width + pad.x * 2}px"
			style:height="{layout.height + pad.y * 2}px"
		>
			<svg
				class="arrows"
				width={layout.width + pad.x * 2}
				height={layout.height + pad.y * 2}
				aria-hidden="true"
			>
				<defs>
					<marker
						id="map-head"
						viewBox="0 0 8 8"
						refX="7"
						refY="4"
						markerWidth="8"
						markerHeight="8"
						orient="auto"
					>
						<path d="M0 0.5 7.5 4 0 7.5z" fill="context-stroke" />
					</marker>
				</defs>
				{#each layout.edges as edge (`${edge.from}-${edge.to}`)}
					<path
						class={[
							'edge',
							{
								done: layout.cards[edge.from].state === 'done',
								lit: chain?.has(edge.from) && chain?.has(edge.to),
								faded: chain && !(chain.has(edge.from) && chain.has(edge.to))
							}
						]}
						d={arrow(edge.from, edge.to)}
						marker-end="url(#map-head)"
					/>
				{/each}
				{#each tethered as fog (fog.item.id)}
					<path class="tether" d={tether(fog)} />
				{/each}
			</svg>

			{#each layout.lanes as lane, i (lane.session ?? i)}
				{#if lane.session}
					<h2 class="lane-label" style:top="{lane.y + pad.y}px">
						<a
							href={resolve('/w/[workspace]/map/session/[session]', {
								workspace,
								session: lane.session
							})}
						>
							{lane.session}
						</a>
					</h2>
				{/if}
				{#each lane.cards as card (card.id)}
					<MapCardView
						card={{ ...card, x: card.x + pad.x, y: card.y + pad.y }}
						{workspace}
						lit={chain?.has(card.id) ?? false}
						faded={chain !== null && !chain.has(card.id)}
						dimmed={matches !== null && !matches.has(card.id)}
						onactivate={activate}
						ondeactivate={deactivate}
					/>
				{/each}
				{#each lane.fog as fog (fog.item.id)}
					<div
						class={['fog-card', { dismissed: fog.dismissed }]}
						style:left="{fog.x + pad.x}px"
						style:top="{fog.y + pad.y}px"
						style:width="{fog.width}px"
						style:height="{fog.height}px"
					>
						<span class="top">
							<Icon name="fog" />
							<span>{fog.dismissed ? 'Dismissed fog' : 'Fog'}</span>
							<span class="on">{named(fog) ? `on ${named(fog)}` : fog.item.id}</span>
						</span>
						<span class="text">{fog.item.title}</span>
						{#if fog.dismissed}
							<span class="reason">Dismissed: {fog.item.reason ?? 'no reason given'}</span>
						{/if}
					</div>
				{/each}
			{/each}
		</div>
	{/if}
</div>

<style>
	.frame {
		flex: 1;
		min-height: 0;
		overflow: auto;
		background: var(--canvas);
	}
	.frame.narrow {
		background: var(--bg);
	}
	.map {
		position: relative;
	}
	.arrows {
		position: absolute;
		inset: 0 auto auto 0;
		overflow: visible;
		pointer-events: none;
	}
	.edge {
		fill: none;
		stroke: var(--text-3);
		stroke-width: 1.25;
		transition: opacity var(--fast) var(--ease-out);
	}
	.edge.done {
		stroke: var(--line-2);
	}
	.edge.lit {
		stroke: var(--text);
		stroke-width: 1.5;
	}
	.edge.faded {
		opacity: 0.4;
	}
	.tether {
		fill: none;
		stroke: var(--text-3);
		stroke-width: 1.25;
		stroke-dasharray: 2 3;
	}
	.lane-label {
		position: absolute;
		left: var(--gutter);
		right: var(--gutter);
		margin: 0;
		height: 24px;
		display: flex;
		align-items: center;
		border-bottom: 1px solid var(--line);
		font: 600 12px/16px var(--font-ui);
		color: var(--text-2);
	}
	.lane-label a {
		text-decoration: none;
	}
	.lane-label a:hover {
		text-decoration: underline;
		text-underline-offset: 3px;
	}
	.fog-card {
		position: absolute;
		display: flex;
		flex-direction: column;
		justify-content: center;
		gap: 2px;
		padding: 0 var(--space-3);
		border: 1px dashed var(--line-2);
		border-radius: var(--radius-card);
		color: var(--text-2);
	}
	.fog-card .top {
		display: flex;
		align-items: center;
		gap: 6px;
		font: var(--type-meta);
	}
	.fog-card .top :global(.icon) {
		color: var(--text-3);
	}
	.on {
		margin-left: auto;
		font-family: var(--font-mono);
		color: var(--text-3);
	}
	.fog-card .text {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.fog-card.dismissed {
		color: var(--text-3);
		border-style: dotted;
	}
	.fog-card.dismissed .text {
		text-decoration: line-through;
		text-decoration-color: var(--line-2);
	}
	.reason {
		font: var(--type-meta);
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.fog-card:has(.reason) {
		gap: 0;
	}
	/* The list layout, for narrow windows. */
	.list {
		padding: var(--space-3) 0 var(--space-6);
		background: var(--bg);
	}
	.lane-head {
		margin: var(--space-3) 0 0;
		padding: 0 var(--gutter);
		font: 600 12px/24px var(--font-ui);
		color: var(--text-2);
	}
	ol {
		list-style: none;
		margin: 0;
		padding: 0;
	}
	li {
		display: grid;
		grid-template-columns: 32px 16px minmax(0, 1fr);
		column-gap: var(--space-2);
		align-items: center;
		padding: var(--space-2) var(--gutter);
		border-bottom: 1px solid var(--line);
	}
	li .id {
		font: 400 12px/16px var(--font-mono);
		color: var(--text-3);
	}
	li a,
	li .text {
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
		text-decoration: none;
	}
	li .meta {
		grid-column: 3;
		font: var(--type-meta);
		color: var(--text-3);
	}
	li.you .meta {
		color: var(--accent);
	}
	li.dimmed {
		opacity: 0.35;
	}
	li.fog {
		color: var(--text-2);
	}
	li.fog :global(.icon) {
		color: var(--text-3);
	}
</style>
