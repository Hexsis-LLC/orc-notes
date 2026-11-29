<script lang="ts">
	import { page } from '$app/state';
	import type { ReferenceTarget } from '$lib/api';
	import Placeholder from '$lib/components/Placeholder.svelte';
	import { setCurrentTarget } from '$lib/nav/current.svelte';

	setCurrentTarget((): ReferenceTarget => ({
		kind: 'human_note',
		workspace: page.params.workspace!,
		entry: page.params.entry!
	}));
</script>

<Placeholder title="Human note" about="The entry's detail with its human note in view." />
