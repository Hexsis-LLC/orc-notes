<script lang="ts">
	import { page } from '$app/state';
	import type { ReferenceTarget } from '$lib/api';
	import Placeholder from '$lib/components/Placeholder.svelte';
	import { setCurrentTarget } from '$lib/nav/current.svelte';

	setCurrentTarget((): ReferenceTarget => ({
		kind: 'workspace',
		workspace: page.params.workspace!
	}));
</script>

<Placeholder
	title="Instructions"
	about="The workspace's instructions and the reference generated from its workflows."
/>
