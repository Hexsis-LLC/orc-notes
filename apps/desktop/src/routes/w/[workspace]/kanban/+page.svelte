<script lang="ts">
	import { page } from '$app/state';
	import type { ReferenceTarget } from '$lib/api';
	import Placeholder from '$lib/components/Placeholder.svelte';
	import { setCurrentTarget } from '$lib/nav/current.svelte';
	import { filterFromParams } from '$lib/nav/filter';

	setCurrentTarget((): ReferenceTarget => ({
		kind: 'view',
		workspace: page.params.workspace!,
		filter: filterFromParams(page.url.searchParams)
	}));
</script>

<Placeholder title="Kanban" about="The workspace's entries in one column per status group." />
