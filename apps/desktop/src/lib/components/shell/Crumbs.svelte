<!--
	The breadcrumb (FR-038): where you are, as a lineage. Each crumb but the
	last goes up to its level, where the place you came from is highlighted.
	A long trail folds its middle crumbs into a "…" menu, as a macOS path
	control does, keeping the first and the last two.
-->
<script lang="ts">
	import type { Crumb } from '$lib/nav/current.svelte';
	import { tick } from 'svelte';
	import { crumbsFoldMarksWaiting, crumbsShown, foldCrumbs } from '$lib/nav/lineage';
	import Icon from '../Icon.svelte';
	import StatusGlyph from '../StatusGlyph.svelte';

	let {
		crumbs,
		width = Infinity
	}: {
		crumbs: Crumb[];
		/** The breadcrumb's width, which sets how many crumbs show. */
		width?: number;
	} = $props();

	let folded = $derived(foldCrumbs(crumbs, crumbsShown(width)));
	/**
	 * What waits on you inside the folded levels: the outermost one's count
	 * holds every level inside it, so the largest is all of them.
	 */
	let hiddenWaiting = $derived(Math.max(0, ...folded.hidden.map((c) => c.waiting ?? 0)));
	let open = $state(false);
	let menu: HTMLElement | undefined;
	const track = (element: HTMLElement) => {
		menu = element;
	};

	const items = () => [...(menu?.querySelectorAll<HTMLElement>('[role="menuitem"]') ?? [])];

	/** Opens or closes the menu; opening it gives its first item focus. */
	async function toggle() {
		open = !open;
		if (!open) return;
		await tick();
		items()[0]?.focus();
	}

	/** A menu's keys: Up and Down move through its items, wrapping; Home and End jump; Esc closes. */
	function onkeydown(event: KeyboardEvent) {
		if (!open) return;
		if (event.key === 'Escape') {
			event.preventDefault();
			open = false;
			menu?.querySelector<HTMLButtonElement>('.more')?.focus();
			return;
		}
		const list = items();
		const at = list.indexOf(document.activeElement as HTMLElement);
		const next =
			event.key === 'ArrowDown'
				? (at + 1) % list.length
				: event.key === 'ArrowUp'
					? (at - 1 + list.length) % list.length
					: event.key === 'Home'
						? 0
						: event.key === 'End'
							? list.length - 1
							: null;
		if (next === null || list.length === 0) return;
		event.preventDefault();
		list[next].focus();
	}

	function onfocusout(event: FocusEvent) {
		if (!menu?.contains(event.relatedTarget as Node | null)) open = false;
	}
</script>

<!-- Each crumb's href is already resolved by the screen that set it. -->
<!-- eslint-disable svelte/no-navigation-without-resolve -->
{#snippet crumb(item: Crumb, current: boolean)}
	{#if item.href && !current}
		<a
			class="crumb"
			href={item.href}
			data-show-place={item.place?.key}
			data-place-label={item.place?.label}
			title={item.id ? `${item.id} ${item.label}` : undefined}
		>
			{#if item.id}<span class="id">{item.id}</span>{/if}<span class="text">
				{item.label}
			</span>{#if item.waiting}<span
					class={crumbsFoldMarksWaiting(width) ? 'waiting' : 'visually-hidden'}
					title={`${item.waiting} waiting on you inside ${item.id ?? item.label}`}
				>
					<StatusGlyph state="you" />{item.waiting}<span class="visually-hidden">
						&nbsp;waiting on you inside
					</span>
				</span>{/if}
		</a>
	{:else}
		<span
			class={['crumb', { current }]}
			aria-current={current ? 'page' : undefined}
			title={item.id ? `${item.id} ${item.label}` : undefined}
		>
			{#if item.id}<span class="id">{item.id}</span>{/if}<span class="text">
				{item.label}
			</span>{#if item.waiting}<span
					class={crumbsFoldMarksWaiting(width) ? 'waiting' : 'visually-hidden'}
					title={`${item.waiting} waiting on you inside ${item.id ?? item.label}`}
				>
					<StatusGlyph state="you" />{item.waiting}<span class="visually-hidden">
						&nbsp;waiting on you inside
					</span>
				</span>{/if}
		</span>
	{/if}
{/snippet}

{#snippet sep()}
	<span class="sep" aria-hidden="true"><Icon name="chevronRight" /></span>
{/snippet}

{#each folded.first as item, i (i)}
	{#if i > 0}{@render sep()}{/if}
	{@render crumb(item, folded.last.length === 0 && i === folded.first.length - 1)}
{/each}
{#if folded.hidden.length > 0}
	{#if folded.first.length > 0}{@render sep()}{/if}
	<!-- svelte-ignore a11y_no_static_element_interactions -->
	<span class="fold" {@attach track} {onkeydown} {onfocusout}>
		<button
			class="more"
			type="button"
			aria-label={`${folded.hidden.length} more ${folded.hidden.length === 1 ? 'level' : 'levels'}${hiddenWaiting ? `, ${hiddenWaiting} waiting on you` : ''}`}
			aria-haspopup="menu"
			aria-expanded={open}
			onclick={() => void toggle()}
		>
			…{#if hiddenWaiting && crumbsFoldMarksWaiting(width)}<span class="waiting">
					<StatusGlyph state="you" />{hiddenWaiting}
				</span>{/if}
		</button>
		{#if open}
			<span class="menu" role="menu">
				{#each folded.hidden as item, i (i)}
					<a
						role="menuitem"
						href={item.href}
						data-show-place={item.place?.key}
						data-place-label={item.place?.label}
						onclick={() => (open = false)}
					>
						{#if item.id}<span class="id">{item.id}</span>{/if}<span class="text">
							{item.label}
						</span>{#if item.waiting}<span class="waiting">
								<StatusGlyph state="you" />{item.waiting}<span class="visually-hidden">
									&nbsp;waiting on you inside
								</span>
							</span>{/if}
					</a>
				{/each}
			</span>
		{/if}
	</span>
{/if}
{#each folded.last as item, i (i)}
	{#if folded.first.length > 0 || folded.hidden.length > 0 || i > 0}
		{@render sep()}
	{/if}
	{@render crumb(item, i === folded.last.length - 1)}
{/each}

<!-- eslint-enable svelte/no-navigation-without-resolve -->

<style>
	.crumb {
		display: inline-flex;
		align-items: baseline;
		gap: 6px;
		min-width: 0;
		max-width: 280px;
		color: var(--text-3);
		text-decoration: none;
		white-space: nowrap;
	}
	.text {
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	/* What waits on you inside this level, so a branch beside the one you're in
	   still shows it (FR-040). */
	.waiting {
		flex: none;
		display: inline-flex;
		align-items: center;
		gap: 3px;
		align-self: center;
		font: 500 12px/16px var(--font-ui);
		font-variant-numeric: tabular-nums;
		color: var(--accent);
	}
	.id {
		flex: none;
		font: var(--type-id);
		color: var(--text-3);
	}
	a.crumb:hover {
		color: var(--text);
	}
	a.crumb:hover .text {
		text-decoration: underline;
		text-underline-offset: 3px;
		text-decoration-color: var(--line-2);
	}
	.current {
		color: var(--text);
		font-weight: 500;
	}
	.sep {
		flex: none;
		display: flex;
		color: var(--line-2);
	}
	.fold {
		position: relative;
		flex: none;
		display: inline-flex;
	}
	.more {
		display: inline-flex;
		align-items: center;
		gap: var(--space-1);
		height: 20px;
		padding: 0 6px;
		border: 0;
		border-radius: 4px;
		background: none;
		color: var(--text-3);
		font: inherit;
		line-height: 20px;
		cursor: pointer;
	}
	.more:hover,
	.more[aria-expanded='true'] {
		background: var(--hover);
		color: var(--text);
	}
	.more:focus-visible,
	.menu a:focus-visible {
		outline: 2px solid var(--accent);
		outline-offset: 1px;
	}
	.menu {
		position: absolute;
		top: calc(100% + var(--space-1));
		left: 0;
		z-index: 30;
		display: flex;
		flex-direction: column;
		min-width: 220px;
		max-width: 360px;
		padding: var(--space-1);
		background: var(--raise);
		border: 1px solid var(--line-2);
		border-radius: var(--radius-card);
	}
	.menu a {
		display: flex;
		align-items: baseline;
		gap: 6px;
		height: var(--control);
		padding: 0 var(--space-2);
		border-radius: var(--radius-control);
		line-height: var(--control);
		color: var(--text);
		text-decoration: none;
		white-space: nowrap;
	}
	.menu a:hover {
		background: var(--hover);
	}
</style>
