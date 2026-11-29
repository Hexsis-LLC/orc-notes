<script lang="ts">
	import '$lib/styles/fonts.css';
	import '$lib/styles/tokens.css';
	import '$lib/styles/base.css';
	import { onMount } from 'svelte';
	import Announcer from '$lib/components/Announcer.svelte';
	import CopyLink from '$lib/components/CopyLink.svelte';
	import AppShell from '$lib/components/shell/AppShell.svelte';
	import OpenReference from '$lib/components/shell/OpenReference.svelte';
	import Sidebar from '$lib/components/shell/Sidebar.svelte';
	import Toolbar from '$lib/components/shell/Toolbar.svelte';
	import { copyReference } from '$lib/nav/copy';
	import { currentView } from '$lib/nav/current.svelte';
	import { listenForDeepLinks } from '$lib/nav/deep-links';
	import { shortcutFor } from '$lib/nav/shortcuts';

	let { children } = $props();

	let focusOpenReference = $state(0);

	// macOS opened an ornotes:// reference: route it like the field does (ADR 0009).
	onMount(listenForDeepLinks);

	function onkeydown(event: KeyboardEvent) {
		const shortcut = shortcutFor(event);
		if (shortcut === 'open-reference') {
			event.preventDefault();
			focusOpenReference += 1;
		} else if (shortcut === 'copy-link' && currentView.target) {
			event.preventDefault();
			void copyReference(currentView.target).catch(() => {});
		}
	}
</script>

<svelte:window {onkeydown} />

<AppShell>
	{#snippet sidebar()}
		<Sidebar>
			<OpenReference focusRequest={focusOpenReference} />
		</Sidebar>
	{/snippet}
	{#snippet toolbar()}
		<Toolbar>
			{#snippet actions()}
				<CopyLink target={currentView.target} shortcut="⌘⇧C" />
			{/snippet}
		</Toolbar>
	{/snippet}
	{@render children()}
</AppShell>

<Announcer />
