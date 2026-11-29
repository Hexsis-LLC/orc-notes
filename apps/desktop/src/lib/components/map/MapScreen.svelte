<!--
	A map screen: the workspace's, a session's, or an entry's (FR-006). It
	reads the map and every entry, so a card blocked by an entry outside the
	map knows whether that blocker is done, and an entry's map can lead back
	through its parents. Filters dim what doesn't match (FR-009), and one
	toggle shows dismissed fog (FR-026).
-->
<script lang="ts">
	import { resolve } from '$app/paths';
	import { api, live, type EntrySummary, type Filter, type MapScope } from '$lib/api';
	import FilterBar from '$lib/components/entries/FilterBar.svelte';
	import { getWorkspace } from '$lib/components/workspace/context';
	import { setCrumbs, type Crumb } from '$lib/nav/current.svelte';
	import { dismissedFog as fogPreference } from '$lib/prefs/preferences.svelte';
	import Icon from '../Icon.svelte';
	import Toggle from '../Toggle.svelte';
	import { dismissedFog, layoutMap, narrows } from './layout';
	import MapKey from './MapKey.svelte';
	import MapView from './MapView.svelte';

	let {
		workspace,
		scope,
		filter,
		path
	}: {
		workspace: string;
		scope: MapScope;
		filter: Filter;
		/** This map's resolved route, for the filter bar. */
		path: string;
	} = $props();

	const context = getWorkspace();

	const result = live(async () => {
		const [map, all] = await Promise.all([
			api.map(workspace, scope),
			api.entries(workspace, { all: true })
		]);
		return { map, entries: new Map(all.entries.map((e) => [e.id, e])) };
	});

	// The entries matching the filters, or null when nothing narrows them.
	const matching = live(async () => {
		if (!narrows(filter)) return null;
		const { entries } = await api.entries(workspace, { ...filter, all: true, deleted: undefined });
		return new Set(entries.map((e) => e.id));
	});

	let layout = $derived(
		result.value
			? layoutMap(result.value.map, {
					showDismissed: fogPreference.show,
					groupOf: (id) => result.value?.entries.get(id)?.status_group
				})
			: null
	);
	let dismissed = $derived(result.value ? dismissedFog(result.value.map) : 0);
	let root = $derived(scope.entry ? (result.value?.entries.get(scope.entry) ?? null) : null);

	const mapHref = () => resolve('/w/[workspace]/map', { workspace });
	const sessionHref = (session: string) =>
		resolve('/w/[workspace]/map/session/[session]', { workspace, session });
	const entryHref = (entry: string) =>
		resolve('/w/[workspace]/map/entry/[entry]', { workspace, entry });

	/** The parents of an entry, outermost first. */
	function parentsOf(entry: EntrySummary, entries: Map<string, EntrySummary>): EntrySummary[] {
		const chain: EntrySummary[] = [];
		// A throwaway guard against a parent loop, not state.
		// eslint-disable-next-line svelte/prefer-svelte-reactivity
		const seen = new Set<string>([entry.id]);
		let next = entry.parent ? entries.get(entry.parent) : undefined;
		while (next && !seen.has(next.id)) {
			seen.add(next.id);
			chain.unshift(next);
			next = next.parent ? entries.get(next.parent) : undefined;
		}
		return chain;
	}

	// A session's or an entry's map leads back to the maps above it.
	setCrumbs(() => {
		const base: Crumb[] = [
			{ label: 'Workspaces', href: resolve('/') },
			{ label: workspace, href: resolve('/w/[workspace]', { workspace }) }
		];
		if (scope.session)
			return [...base, { label: 'Map', href: mapHref() }, { label: scope.session }];
		if (scope.entry) {
			const entries = result.value?.entries;
			const entry = entries?.get(scope.entry);
			if (!entries || !entry)
				return [...base, { label: 'Map', href: mapHref() }, { label: scope.entry }];
			return [
				...base,
				{ label: 'Map', href: mapHref() },
				{ label: entry.session, href: sessionHref(entry.session) },
				...parentsOf(entry, entries).map((p) => ({ label: p.id, href: entryHref(p.id) })),
				{ label: entry.id }
			];
		}
		return null;
	});

	let label = $derived(
		scope.entry
			? `Entry map: ${scope.entry}`
			: scope.session
				? `Session map: ${scope.session}`
				: `Workspace map: ${workspace}`
	);
</script>

<FilterBar
	{filter}
	{path}
	sessions={context?.value?.sessions ?? []}
	workflows={context?.value?.workflows ?? []}
>
	{#snippet end()}
		<Toggle
			label="Show dismissed fog"
			pressed={fogPreference.show}
			count={dismissed}
			onclick={() => fogPreference.set(!fogPreference.show)}
		/>
	{/snippet}
</FilterBar>

{#if root}
	<div class="root">
		<span class="id">{root.id}</span>
		<h2>{root.title}</h2>
		<a href={resolve('/w/[workspace]/entry/[entry]', { workspace, entry: root.id })}>
			Open detail<Icon name="arrowRight" />
		</a>
	</div>
{/if}

<div class="screen">
	{#if result.error && !result.value}
		<p class="empty">Couldn't read the map: {result.error.message}</p>
	{:else if layout && layout.lanes.length === 0}
		<p class="empty">Nothing on this map yet.</p>
	{:else if layout}
		<MapView {layout} {workspace} {label} matches={matching.value ?? null} />
		<div class="key"><MapKey /></div>
	{/if}
</div>

<style>
	.root {
		flex: none;
		display: flex;
		align-items: baseline;
		gap: var(--space-3);
		padding: var(--space-3) var(--gutter);
		border-bottom: 1px solid var(--line);
	}
	.root .id {
		font: 400 13px/20px var(--font-mono);
		color: var(--text-3);
	}
	.root h2 {
		margin: 0;
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
		font: 600 15px/24px var(--font-ui);
	}
	.root a {
		margin-left: auto;
		flex: none;
		display: inline-flex;
		align-items: center;
		gap: 4px;
		font: var(--type-meta);
		color: var(--text-2);
		text-decoration: none;
	}
	.root a:hover {
		color: var(--text);
	}
	.screen {
		position: relative;
		flex: 1;
		min-height: 0;
		display: flex;
		flex-direction: column;
	}
	.key {
		position: absolute;
		right: var(--gutter);
		bottom: var(--gutter);
	}
	@media (max-width: 900px) {
		.key {
			display: none;
		}
	}
	.empty {
		margin: var(--space-5) var(--gutter);
		color: var(--text-2);
	}
</style>
