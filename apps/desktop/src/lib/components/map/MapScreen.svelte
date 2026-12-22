<!--
	A map screen: the workspace's, a session's, or an entry's (FR-006). It
	reads the map and every entry, so a card blocked by an entry outside the
	map knows whether that blocker is done, and an entry's map can lead back
	through its parents, each opened on the entry it came from. Filters dim
	what doesn't match (FR-009), one toggle shows dismissed fog (FR-026), and
	each map remembers where it was panned and zoomed (FR-032).
-->
<script lang="ts">
	import { resolve } from '$lib/nav/route';
	import { api, live, type Filter, type MapScope } from '$lib/api';
	import FilterBar from '$lib/components/entries/FilterBar.svelte';
	import { getWorkspace } from '$lib/components/workspace/context';
	import { otherMachines } from '$lib/components/workspace/machines';
	import { setCrumbs } from '$lib/nav/current.svelte';
	import { chainTo, entryLineage, workspaceCrumb } from '$lib/nav/lineage';
	import { dismissedFog as fogPreference } from '$lib/prefs/preferences.svelte';
	import Icon from '../Icon.svelte';
	import OnMachine from '../OnMachine.svelte';
	import Toggle from '../Toggle.svelte';
	import { dismissedFog, layoutMap, narrows } from './layout';
	import MapView from './MapView.svelte';

	let {
		workspace,
		scope,
		filter,
		path,
		focus = null
	}: {
		workspace: string;
		scope: MapScope;
		filter: Filter;
		/** This map's resolved route, for the filter bar. */
		path: string;
		/** The entry the map opens centred on, from `?focus=`. */
		focus?: string | null;
	} = $props();

	const context = getWorkspace();
	let machines = $derived(otherMachines(context?.value));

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

	// A session's map, and an entry's own map as a lineage up through every
	// parent (FR-038); the workspace map's breadcrumb is its tab's.
	setCrumbs(() => {
		if (scope.session)
			return [
				workspaceCrumb(workspace),
				{ label: 'Map', href: resolve('/w/[workspace]/map', { workspace }) },
				{ label: scope.session }
			];
		if (scope.entry) {
			const entries = result.value?.entries;
			const chain = entries ? chainTo(scope.entry, (id) => entries.get(id)) : [];
			if (chain.length === 0)
				return [
					workspaceCrumb(workspace),
					{ label: 'Map', href: resolve('/w/[workspace]/map', { workspace }) },
					{ id: scope.entry, label: '' }
				];
			return entryLineage(workspace, chain, 'map');
		}
		return null;
	});

	/** The key this map's pan and zoom are remembered by on this machine. */
	let view = $derived(
		scope.entry
			? `${workspace}/entry/${scope.entry}`
			: scope.session
				? `${workspace}/session/${scope.session}`
				: workspace
	);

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
	<!-- Whose map this is: an entry's own, inside its parents' (FR-038). -->
	<div class="root">
		<span class="glyph" title="{root.id}'s own map"><Icon name="map" /></span>
		<span class="id">{root.id}</span>
		<h2>{root.title}</h2>
		<a href={resolve('/w/[workspace]/entry/[entry]', { workspace, entry: root.id })}>
			Open detail<Icon name="arrowRight" />
		</a>
	</div>
{:else if scope.session}
	<!-- Whose map this is: a session's, which opens its Overview (FR-023). -->
	<div class="root">
		<span class="glyph" title="{scope.session}'s map"><Icon name="session" /></span>
		<h2 class={{ named: machines[scope.session] }}>
			{scope.session}<OnMachine machine={machines[scope.session]} />
		</h2>
		<a
			href={resolve('/w/[workspace]/session/[session]/overview', {
				workspace,
				session: scope.session
			})}
		>
			Open overview<Icon name="arrowRight" />
		</a>
	</div>
{/if}

<div class="screen">
	{#if matching.error && narrows(filter)}
		<!-- The filter read failed: say so, since no card is dimmed. -->
		<p class="filter-error" role="status">
			Couldn't apply the filters: {matching.error.message}. Every card shows undimmed.
		</p>
	{/if}
	{#if result.error && !result.value}
		<p class="empty">Couldn't read the map: {result.error.message}</p>
	{:else if layout && layout.lanes.length === 0}
		<p class="empty">Nothing on this map yet.</p>
	{:else if layout}
		<MapView
			{layout}
			{workspace}
			{machines}
			{label}
			{view}
			{focus}
			matches={matching.error ? null : (matching.value ?? null)}
		/>
	{/if}
</div>

<style>
	.filter-error {
		flex: none;
		margin: 0;
		padding: var(--space-2) var(--gutter);
		border-bottom: 1px solid var(--line);
		font: var(--type-meta);
		color: var(--text-2);
	}
	.root {
		flex: none;
		display: flex;
		align-items: baseline;
		gap: var(--space-3);
		padding: var(--space-3) var(--gutter);
		border-bottom: 1px solid var(--line);
	}
	/* On the heading's first line, however many it takes. */
	.root .glyph {
		align-self: flex-start;
		display: flex;
		align-items: center;
		height: 24px;
		color: var(--text-3);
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
	/* With the machine it's on, a session's heading takes the lines it needs. */
	.root h2.named {
		white-space: normal;
		overflow-wrap: anywhere;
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
	.empty {
		margin: var(--space-5) var(--gutter);
		color: var(--text-2);
	}
</style>
