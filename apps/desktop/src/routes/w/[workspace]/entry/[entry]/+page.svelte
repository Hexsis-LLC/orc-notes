<script lang="ts">
	import { page } from '$app/state';
	import type { ReferenceTarget } from '$lib/api';
	import Placeholder from '$lib/components/Placeholder.svelte';
	import { setCurrentTarget } from '$lib/nav/current.svelte';

	setCurrentTarget((): ReferenceTarget => ({
		kind: 'entry',
		workspace: page.params.workspace!,
		entry: page.params.entry!
	}));
</script>

<Placeholder title="Entry" about="The entry's human note, agent notes, links, and versions." />
