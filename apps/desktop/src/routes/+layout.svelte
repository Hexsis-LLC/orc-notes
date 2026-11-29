<script lang="ts">
	import '$lib/styles/fonts.css';
	import '$lib/styles/tokens.css';
	import '$lib/styles/base.css';
	import AppShell from '$lib/components/shell/AppShell.svelte';
	import Sidebar from '$lib/components/shell/Sidebar.svelte';
	import Toolbar from '$lib/components/shell/Toolbar.svelte';

	let { children } = $props();
</script>

<AppShell>
	{#snippet sidebar()}
		<Sidebar />
	{/snippet}
	{#snippet toolbar()}
		<Toolbar />
	{/snippet}
	{@render children()}
</AppShell>
