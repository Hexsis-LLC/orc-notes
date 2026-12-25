<!--
	One entry on the map (FR-006): its ID, its state as a glyph and a word, its
	title, and its child and open-fog counts. Activating it opens the entry's
	own map when it has one, or else its detail; its detail and its copy link
	are always offered too.
-->
<script lang="ts">
	import { resolve } from '$lib/nav/route';
	import { itemKey, onMachine } from '$lib/nav/machine';
	import { placeKey } from '$lib/nav/places';
	import CopyLink from '../CopyLink.svelte';
	import MachineMark from '../MachineMark.svelte';
	import RollupMarks from '../entries/RollupMarks.svelte';
	import Icon from '../Icon.svelte';
	import StatusGlyph from '../StatusGlyph.svelte';
	import { stateLabels, type MapCard } from './layout';

	let {
		card,
		workspace: open,
		lit = false,
		faded = false,
		dimmed = false,
		onactivate,
		ondeactivate
	}: {
		card: MapCard;
		/** The open workspace's key. */
		workspace: string;
		lit?: boolean;
		faded?: boolean;
		dimmed?: boolean;
		onactivate: (key: string) => void;
		ondeactivate: (key: string) => void;
	} = $props();

	/** The card's ID, with its machine's name when it's another machine's. */
	let named = $derived(card.id + onMachine(card.whose));

	/** The card's own workspace's key: another machine's, in a shared workspace. */
	let workspace = $derived(itemKey(open, card.whose));

	let detail = $derived(resolve('/w/[workspace]/entry/[entry]', { workspace, entry: card.id }));
	// The card opens its own map when it has one, or else its detail.
	let ownMap = $derived(resolve('/w/[workspace]/map/entry/[entry]', { workspace, entry: card.id }));
	let label = $derived(
		[
			card.id,
			card.title,
			stateLabels[card.state],
			workspace !== open && card.whose.machine ? `on ${card.whose.machine.name}, read-only` : '',
			card.children ? `${card.children} ${card.children === 1 ? 'child' : 'children'}` : '',
			card.fog ? `${card.fog} fog` : '',
			card.outside.length ? `blocked by ${card.outside.join(', ')} outside this map` : ''
		]
			.filter(Boolean)
			.join(', ')
	);

	function onfocusout(event: FocusEvent) {
		const self = event.currentTarget as HTMLElement;
		if (!self.contains(event.relatedTarget as Node | null)) ondeactivate(card.key);
	}
</script>

<!-- detail and ownMap are resolved routes. -->
<!-- eslint-disable svelte/no-navigation-without-resolve -->
<div
	class={['card', card.state, { compact: card.state === 'done', lit, faded, dimmed }]}
	style:left="{card.x}px"
	style:top="{card.y}px"
	style:width="{card.width}px"
	style:height="{card.height}px"
	data-entry={card.key}
	data-place={placeKey(workspace, card.id)}
	data-place-label={`${card.id}, ${card.title}`}
	role="group"
	aria-label={named}
	onpointerenter={() => onactivate(card.key)}
	onpointerleave={() => ondeactivate(card.key)}
	onfocusin={() => onactivate(card.key)}
	{onfocusout}
>
	<div class="top">
		<span class="id">{card.id}</span>
		<StatusGlyph state={card.state} />
		<span class="state">{stateLabels[card.state]}</span>
		{#if card.state === 'done'}
			<a class="title" href={card.drills ? ownMap : detail} aria-label={label} data-opener>
				{card.title}
			</a>
		{/if}
		<MachineMark item={card.whose} />
		<span class="counts">
			{#if card.outside.length}
				<span class="outside" title="Blocked by entries outside this map">
					<Icon name="arrowRight" />{card.outside.join(' ')}
				</span>
			{/if}
			{#if card.rollup}
				<!-- What waits on you inside, at any depth, beside the card's own status (FR-040). -->
				<RollupMarks rollup={card.rollup} {workspace} entry={named} progress={false} />
			{/if}
			{#if card.drills}
				<!-- It opens its own map: the map glyph, done of total inside, fog inside,
				     and a quiet mark when some are blocked (FR-038, FR-040). -->
				<span
					class="opens"
					title={card.rollup
						? `Opens ${card.id}'s map: ${card.rollup.done} of ${card.rollup.total} inside done${card.rollup.open_fog ? `, ${card.rollup.open_fog} open fog inside` : ''}${card.rollup.blocked ? `, ${card.rollup.blocked} blocked` : ''}`
						: `Opens ${card.id}'s map`}
				>
					<Icon name="map" />{#if card.rollup}{card.rollup.done}/{card.rollup
							.total}{:else}{card.children}{/if}
					{#if card.rollup?.open_fog}<span class="dot" aria-hidden="true"></span><Icon
							name="fog"
						/>{card.rollup.open_fog}{/if}
					{#if card.rollup?.blocked}<span class="dot" aria-hidden="true"></span><StatusGlyph
							state="blocked"
						/>{/if}
				</span>
			{/if}
			{#if card.fog}
				<span class="count" title="Open fog on this entry"><Icon name="fog" />{card.fog}</span>
			{/if}
		</span>
		<span class="actions">
			{#if card.drills}
				<a
					class="action"
					href={detail}
					aria-label={`Open the detail of ${named}`}
					title="Open detail"
				>
					<Icon name="arrowRight" />
				</a>
			{/if}
			<CopyLink
				label={`Copy link to ${named}`}
				target={{ kind: 'entry', workspace, entry: card.id }}
				compact
			/>
		</span>
	</div>
	{#if card.state !== 'done'}
		<a class="title" href={card.drills ? ownMap : detail} aria-label={label} data-opener>
			{card.title}
		</a>
	{/if}
</div>

<!-- eslint-enable svelte/no-navigation-without-resolve -->

<style>
	.card {
		position: absolute;
		display: flex;
		flex-direction: column;
		justify-content: center;
		gap: 2px;
		padding: 0 var(--space-3);
		background: var(--raise);
		border: 1px solid var(--line-2);
		border-radius: var(--radius-card);
		transition:
			opacity var(--fast) var(--ease-out),
			border-color var(--fast) var(--ease-out);
	}
	.card:hover,
	.card.lit {
		border-color: var(--text-3);
	}
	.card:focus-within {
		border-color: var(--text-2);
	}
	.card.you {
		border-color: var(--accent-line);
		background: var(--accent-soft);
	}
	.card.faded {
		opacity: 0.55;
	}
	.card.dimmed {
		opacity: 0.35;
	}
	.card.dimmed.lit {
		opacity: 0.6;
	}
	.top {
		display: flex;
		align-items: center;
		gap: 6px;
		min-width: 0;
		font: var(--type-meta);
		color: var(--text-2);
	}
	.id {
		flex: none;
		width: 28px;
		font: 400 12px/16px var(--font-mono);
		color: var(--text-3);
	}
	.you .state {
		color: var(--accent);
	}
	.title {
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
		font-weight: 500;
		color: var(--text);
		text-decoration: none;
		outline: none;
	}
	/* The title link covers the card, so the whole card activates it. */
	.title::after {
		content: '';
		position: absolute;
		inset: 0;
		border-radius: inherit;
	}
	.title:focus-visible::after {
		outline: 2px solid var(--accent);
		outline-offset: 1px;
	}
	/* The title keeps its room on a done card's one line. */
	.compact :global(.machine) {
		flex: 0 1 auto;
		max-width: 45%;
	}
	.state,
	.counts,
	.actions {
		flex: none;
	}
	.counts,
	.actions {
		position: relative;
		z-index: 1;
		display: flex;
		align-items: center;
		gap: var(--space-3);
	}
	.counts {
		margin-left: auto;
		pointer-events: none;
	}
	/* A roll-up's list opens over the cards beside this one. */
	.card:has(:global(.rollup.open)) {
		z-index: 5;
	}
	.opens :global(.glyph),
	.opens :global(svg) {
		flex: none;
	}
	.opens {
		display: inline-flex;
		align-items: center;
		gap: 4px;
		height: 20px;
		padding: 0 6px;
		border: 1px solid var(--line-2);
		border-radius: 4px;
		color: var(--text-2);
		font-variant-numeric: tabular-nums;
	}
	.opens .dot {
		width: 1px;
		height: 10px;
		margin: 0 2px;
		background: var(--line-2);
	}
	.count,
	.outside {
		display: inline-flex;
		align-items: center;
		gap: 4px;
		color: var(--text-3);
	}
	.outside {
		font-family: var(--font-mono);
	}
	/* Detail and copy link show while the card is pointed at or focused. */
	.actions {
		gap: 0;
		width: 0;
		overflow: hidden;
	}
	.card:hover .actions,
	.card:focus-within .actions {
		width: auto;
		overflow: visible;
	}
	.action {
		display: inline-flex;
		align-items: center;
		justify-content: center;
		width: 24px;
		height: 24px;
		border-radius: var(--radius-control);
		color: var(--text-3);
	}
	.action:hover {
		color: var(--text);
		background: var(--hover);
	}
	.action:focus-visible {
		outline: 2px solid var(--accent);
		outline-offset: -2px;
	}
	/* Done cards collapse to one dimmed line. */
	.compact {
		flex-direction: row;
		align-items: center;
		background: transparent;
		border-color: var(--line);
	}
	.compact .top {
		flex: 1;
	}
	.compact .state {
		position: absolute;
		width: 1px;
		height: 1px;
		overflow: hidden;
		clip-path: inset(50%);
	}
	.compact .title {
		flex: 1;
		font-weight: 400;
		font-size: 13px;
		line-height: 20px;
		color: var(--text-2);
	}
</style>
