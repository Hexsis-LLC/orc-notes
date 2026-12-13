<!--
	What's inside an entry, rolled up beside its own status (FR-040): the
	entries waiting on you inside, at any depth, in the accent, with a list
	that opens each of them over its place on the map; then how many are done
	of how many, open fog, and a quiet mark when some are blocked. A parent
	never hides that something inside it waits on you.
-->
<script lang="ts">
	import { resolve } from '$lib/nav/route';
	import type { Rollup } from '$lib/api';
	import { placeHref } from '$lib/nav/map-place';
	import { placeKey } from '$lib/nav/places';
	import Icon from '../Icon.svelte';
	import StatusGlyph from '../StatusGlyph.svelte';

	let {
		rollup,
		workspace,
		entry,
		interactive = true,
		progress = true,
		insideHref
	}: {
		rollup: Rollup;
		workspace: string;
		/** The entry the roll-up is of, for the list's name. */
		entry: string;
		/** Whether the waiting count opens a list; inside a link it can't. */
		interactive?: boolean;
		/** Whether to show done of total, fog, and blocked too. */
		progress?: boolean;
		/** Where what's inside shows as a level, such as the list of its children. */
		insideHref?: string;
	} = $props();

	let open = $state(false);
	let root: HTMLElement | undefined;
	const track = (element: HTMLElement) => {
		root = element;
	};

	let waiting = $derived(rollup.waiting.length);
	let names = $derived(rollup.waiting.map((w) => `${w.id} ${w.title}`).join('\n'));
	let summary = $derived(
		`${waiting} waiting on you inside ${entry}` + (waiting ? `:\n${names}` : '')
	);

	function onwindowkeydown(event: KeyboardEvent) {
		if (event.key !== 'Escape' || !open) return;
		event.preventDefault();
		open = false;
		root?.querySelector<HTMLButtonElement>('.waiting')?.focus();
	}

	function onwindowpointerdown(event: PointerEvent) {
		if (open && !root?.contains(event.target as Node | null)) open = false;
	}
</script>

<svelte:window onkeydown={onwindowkeydown} onpointerdown={onwindowpointerdown} />

<span class={['rollup', { open }]} {@attach track}>
	{#if waiting > 0}
		{#if interactive}
			<button
				class="waiting"
				type="button"
				aria-expanded={open}
				aria-label={`${waiting} waiting on you inside ${entry}`}
				title={summary}
				onclick={(event) => {
					event.stopPropagation();
					open = !open;
				}}
			>
				<StatusGlyph state="you" />{waiting}
			</button>
		{:else}
			<span class="waiting" title={summary}>
				<StatusGlyph state="you" />{waiting}<span class="visually-hidden">
					&nbsp;waiting on you inside
				</span>
			</span>
		{/if}
	{/if}
	{#if progress}
		<span
			class="quiet"
			title={`${rollup.done} of ${rollup.total} inside done${rollup.open_fog ? `, ${rollup.open_fog} open fog` : ''}${rollup.blocked ? `, ${rollup.blocked} blocked` : ''}`}
		>
			{#if insideHref}
				<!-- A resolved list route filtered to this entry's children. -->
				<!-- eslint-disable svelte/no-navigation-without-resolve -->
				<a
					class="done inside"
					href={insideHref}
					aria-label={`${rollup.done}/${rollup.total} inside done: show what's inside ${entry}`}
				>
					{rollup.done}/{rollup.total}
				</a>
				<!-- eslint-enable svelte/no-navigation-without-resolve -->
			{:else}
				<span class="done">{rollup.done}/{rollup.total}</span><span class="visually-hidden">
					&nbsp;inside done
				</span>
			{/if}
			{#if rollup.open_fog}<Icon name="fog" />{rollup.open_fog}<span class="visually-hidden">
					&nbsp;open fog
				</span>{/if}
			{#if rollup.blocked}<span class="blocked">
					<StatusGlyph state="blocked" /><span class="visually-hidden">
						{rollup.blocked} blocked inside
					</span>
				</span>{/if}
		</span>
	{/if}
	{#if open}
		<span class="list" role="group" aria-label={`Waiting on you inside ${entry}`}>
			<span class="head">Waiting on you inside {entry}</span>
			{#each rollup.waiting as item (item.id)}
				<span
					class="item"
					data-place={placeKey(workspace, item.id)}
					data-place-label={`${item.id}, ${item.title}`}
				>
					<!-- The entry opens over its place on the map it's in (FR-033). -->
					<a
						href={resolve('/w/[workspace]/entry/[entry]', { workspace, entry: item.id })}
						data-via={placeHref(workspace, item.id, item.parent)}
						onclick={() => (open = false)}
					>
						<span class="id">{item.id}</span><span class="title">{item.title}</span>
					</a>
				</span>
			{/each}
		</span>
	{/if}
</span>

<style>
	.rollup {
		position: relative;
		display: inline-flex;
		align-items: center;
		gap: var(--space-2);
		pointer-events: auto;
		font: var(--type-meta);
		font-variant-numeric: tabular-nums;
	}
	.waiting {
		display: inline-flex;
		align-items: center;
		gap: 4px;
		height: 20px;
		padding: 0 6px;
		border: 1px solid var(--accent-line);
		border-radius: 4px;
		background: var(--accent-soft);
		color: var(--accent);
		font: inherit;
		font-weight: 500;
	}
	button.waiting {
		cursor: pointer;
	}
	button.waiting:hover,
	.open button.waiting {
		border-color: var(--accent);
	}
	button.waiting:focus-visible {
		outline: 2px solid var(--accent);
		outline-offset: 1px;
	}
	.quiet {
		display: inline-flex;
		align-items: center;
		gap: 4px;
		color: var(--text-3);
	}
	.inside {
		color: inherit;
		text-decoration: none;
	}
	.inside:hover {
		color: var(--text);
		text-decoration: underline;
		text-underline-offset: 3px;
	}
	.blocked {
		display: inline-flex;
		margin-left: 2px;
	}
	.list {
		position: absolute;
		top: calc(100% + var(--space-1));
		left: 0;
		z-index: 30;
		display: flex;
		flex-direction: column;
		min-width: 240px;
		max-width: 340px;
		padding: var(--space-1);
		background: var(--raise);
		border: 1px solid var(--line-2);
		border-radius: var(--radius-card);
		color: var(--text);
		text-align: left;
	}
	.head {
		padding: var(--space-1) var(--space-2);
		color: var(--text-3);
	}
	.item a {
		display: flex;
		align-items: baseline;
		gap: var(--space-2);
		height: var(--control);
		padding: 0 var(--space-2);
		border-radius: var(--radius-control);
		line-height: var(--control);
		color: var(--text);
		text-decoration: none;
		white-space: nowrap;
	}
	.item a:hover {
		background: var(--hover);
	}
	.item a:focus-visible {
		outline: 2px solid var(--accent);
		outline-offset: -2px;
	}
	.item .id {
		font: var(--type-id);
		color: var(--text-3);
	}
	.item .title {
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
	}
</style>
