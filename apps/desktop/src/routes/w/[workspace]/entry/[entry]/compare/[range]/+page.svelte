<script lang="ts">
	import { page } from '$app/state';
	import type { ReferenceTarget } from '$lib/api';
	import Placeholder from '$lib/components/Placeholder.svelte';
	import { setCurrentTarget } from '$lib/nav/current.svelte';

	function compareTarget(): ReferenceTarget | null {
		const [from, to] = (page.params.range ?? '').split('..').map(Number);
		if (!Number.isInteger(from) || !Number.isInteger(to)) return null;
		return {
			kind: 'compare',
			workspace: page.params.workspace!,
			entry: page.params.entry!,
			from,
			to
		};
	}

	setCurrentTarget(() => compareTarget());
</script>

<Placeholder title="Comparison" about="Two versions of the entry, compared." />
