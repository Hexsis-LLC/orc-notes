<!--
	A map screen: the workspace's, a session's, or an entry's (FR-006). It
	reads the map and every entry's status group, so a card blocked by an
	entry outside the map knows whether that blocker is done.
-->
<script lang="ts">
	import { api, live, type MapScope } from '$lib/api';
	import { dismissedFog } from '$lib/prefs/preferences.svelte';
	import { layoutMap } from './layout';
	import MapKey from './MapKey.svelte';
	import MapView from './MapView.svelte';

	let { workspace, scope, label }: { workspace: string; scope: MapScope; label: string } = $props();

	const result = live(async () => {
		const [map, all] = await Promise.all([
			api.map(workspace, scope),
			api.entries(workspace, { all: true })
		]);
		return { map, groups: new Map(all.entries.map((e) => [e.id, e.status_group])) };
	});

	let layout = $derived(
		result.value
			? layoutMap(result.value.map, {
					showDismissed: dismissedFog.show,
					groupOf: (id) => result.value?.groups.get(id)
				})
			: null
	);
</script>

<div class="screen">
	{#if result.error && !result.value}
		<p class="empty">Couldn't read the map: {result.error.message}</p>
	{:else if layout && layout.lanes.length === 0}
		<p class="empty">Nothing on this map yet.</p>
	{:else if layout}
		<MapView {layout} {workspace} {label} />
		<div class="key"><MapKey /></div>
	{/if}
</div>

<style>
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
