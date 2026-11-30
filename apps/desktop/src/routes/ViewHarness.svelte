<!--
	Test harness: one view inside the app's own layouts, as the router nests
	them, so a test sees the whole window: sidebar, toolbar, workspace tabs,
	and the page.
-->
<script lang="ts">
	import type { Component } from 'svelte';
	import RootLayout from './+layout.svelte';
	import WorkspaceLayout from './w/[workspace]/+layout.svelte';

	let { view: View, inWorkspace }: { view: Component; inWorkspace: boolean } = $props();
</script>

<RootLayout>
	{#if inWorkspace}
		<WorkspaceLayout><View /></WorkspaceLayout>
	{:else}
		<View />
	{/if}
</RootLayout>
