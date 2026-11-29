<script lang="ts">
	import { page } from '$app/state';
	import type { ReferenceTarget } from '$lib/api';
	import Placeholder from '$lib/components/Placeholder.svelte';
	import { setCurrentTarget } from '$lib/nav/current.svelte';

	setCurrentTarget((): ReferenceTarget => ({
		kind: 'version',
		workspace: page.params.workspace!,
		entry: page.params.entry!,
		version: Number(page.params.n)
	}));
</script>

<Placeholder title="Version" about="The entry as it was at this version." />
