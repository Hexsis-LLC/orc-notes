<script lang="ts">
	import { resolve } from '$lib/nav/route';
	import { page } from '$app/state';
	import type { ReferenceTarget } from '$lib/api';
	import MapScreen from '$lib/components/map/MapScreen.svelte';
	import { setCurrentTarget } from '$lib/nav/current.svelte';
	import { filterFromParams } from '$lib/nav/filter';

	let workspace = $derived(page.params.workspace ?? '');
	let session = $derived(page.params.session ?? '');
	let filter = $derived(filterFromParams(page.url.searchParams));
	// The entry the map opens centred on; not a filter, and not part of any reference.
	let focus = $derived(page.url.searchParams.get('focus'));

	setCurrentTarget((): ReferenceTarget => ({ kind: 'session', workspace, session }));
</script>

{#key `${workspace}/${session}`}
	<MapScreen
		{workspace}
		scope={{ session }}
		{filter}
		{focus}
		path={resolve('/w/[workspace]/map/session/[session]', { workspace, session })}
	/>
{/key}
