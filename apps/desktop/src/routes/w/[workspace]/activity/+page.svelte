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

<Placeholder title="Activity" about="Every version written in the workspace, newest first." />
