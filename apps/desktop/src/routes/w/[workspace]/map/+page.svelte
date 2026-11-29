<script lang="ts">
	import { page } from '$app/state';
	import type { ReferenceTarget } from '$lib/api';
	import MapScreen from '$lib/components/map/MapScreen.svelte';
	import { setCurrentTarget } from '$lib/nav/current.svelte';

	let workspace = $derived(page.params.workspace ?? '');

	setCurrentTarget((): ReferenceTarget => ({ kind: 'workspace', workspace }));
</script>

{#key workspace}
	<MapScreen {workspace} scope={{}} label={`Workspace map: ${workspace}`} />
{/key}
