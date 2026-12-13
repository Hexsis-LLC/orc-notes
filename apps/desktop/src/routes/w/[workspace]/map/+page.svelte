<script lang="ts">
	import { resolve } from '$lib/nav/route';
	import { page } from '$app/state';
	import MapScreen from '$lib/components/map/MapScreen.svelte';
	import { setCurrentTarget } from '$lib/nav/current.svelte';
	import { filterFromParams } from '$lib/nav/filter';

	let workspace = $derived(page.params.workspace ?? '');
	let filter = $derived(filterFromParams(page.url.searchParams));
	// The entry the map opens centred on; not a filter, and not part of any reference.
	let focus = $derived(page.url.searchParams.get('focus'));

	// The map with its filters is the workspace's filtered view (FR-009).
	setCurrentTarget(() =>
		Object.keys(filter).length > 0
			? { kind: 'view', workspace, filter }
			: { kind: 'workspace', workspace }
	);
</script>

{#key workspace}
	<MapScreen
		{workspace}
		scope={{}}
		{filter}
		{focus}
		path={resolve('/w/[workspace]/map', { workspace })}
	/>
{/key}
