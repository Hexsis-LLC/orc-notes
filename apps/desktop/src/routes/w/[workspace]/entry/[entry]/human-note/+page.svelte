<script lang="ts">
	import { page } from '$app/state';
	import EntryDetail from '$lib/components/entry/EntryDetail.svelte';
	import { setCurrentTarget } from '$lib/nav/current.svelte';

	let workspace = $derived(page.params.workspace ?? '');
	let entry = $derived(page.params.entry ?? '');

	setCurrentTarget(() => ({ kind: 'human_note', workspace, entry }));
</script>

<EntryDetail {workspace} {entry} focusNote />
