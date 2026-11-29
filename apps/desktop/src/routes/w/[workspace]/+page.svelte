<script lang="ts">
	import { page } from '$app/state';
	import Placeholder from '$lib/components/Placeholder.svelte';
	import { setCurrentTarget } from '$lib/nav/current.svelte';

	setCurrentTarget(() => ({ kind: 'workspace', workspace: page.params.workspace! }));
</script>

<Placeholder title={page.params.workspace ?? ''} about="The workspace in its remembered view." />
