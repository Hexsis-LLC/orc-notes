<script lang="ts">
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import type { ReferenceTarget } from '$lib/api';
	import MapScreen from '$lib/components/map/MapScreen.svelte';
	import { setCurrentTarget } from '$lib/nav/current.svelte';
	import { filterFromParams } from '$lib/nav/filter';

	let workspace = $derived(page.params.workspace ?? '');
	let session = $derived(page.params.session ?? '');
	let filter = $derived(filterFromParams(page.url.searchParams));

	setCurrentTarget((): ReferenceTarget => ({ kind: 'session', workspace, session }));
</script>

{#key `${workspace}/${session}`}
	<MapScreen
		{workspace}
		scope={{ session }}
		{filter}
		path={resolve('/w/[workspace]/map/session/[session]', { workspace, session })}
	/>
{/key}
