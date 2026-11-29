<script lang="ts">
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import type { ReferenceTarget } from '$lib/api';
	import MapScreen from '$lib/components/map/MapScreen.svelte';
	import { setCurrentTarget } from '$lib/nav/current.svelte';
	import { filterFromParams } from '$lib/nav/filter';

	let workspace = $derived(page.params.workspace ?? '');
	let entry = $derived(page.params.entry ?? '');
	let filter = $derived(filterFromParams(page.url.searchParams));

	setCurrentTarget((): ReferenceTarget => ({ kind: 'entry', workspace, entry }));
</script>

{#key `${workspace}/${entry}`}
	<MapScreen
		{workspace}
		scope={{ entry }}
		{filter}
		path={resolve('/w/[workspace]/map/entry/[entry]', { workspace, entry })}
	/>
{/key}
