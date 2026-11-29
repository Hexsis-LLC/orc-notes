<script lang="ts">
	import { page } from '$app/state';
	import type { ReferenceTarget } from '$lib/api';
	import Placeholder from '$lib/components/Placeholder.svelte';
	import { setCurrentTarget } from '$lib/nav/current.svelte';

	setCurrentTarget((): ReferenceTarget => ({
		kind: 'session',
		workspace: page.params.workspace!,
		session: page.params.session!
	}));
</script>

<Placeholder title="Session map" about="A session's top-level entries and fog." />
