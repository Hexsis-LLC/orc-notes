<script lang="ts">
	import '$lib/styles/fonts.css';
	import '$lib/styles/tokens.css';
	import '$lib/styles/base.css';
	import { getCurrentWindow } from '@tauri-apps/api/window';
	import { onMount } from 'svelte';
	import { afterNavigate, goto, onNavigate } from '$app/navigation';
	import { page } from '$app/state';
	import { resolve } from '$app/paths';
	import { api, live } from '$lib/api';
	import Announcer from '$lib/components/Announcer.svelte';
	import Toaster from '$lib/components/shell/Toaster.svelte';
	import DatabaseState from '$lib/components/DatabaseState.svelte';
	import CopyLink from '$lib/components/CopyLink.svelte';
	import AppShell from '$lib/components/shell/AppShell.svelte';
	import HistoryControls from '$lib/components/shell/HistoryControls.svelte';
	import Crumbs from '$lib/components/shell/Crumbs.svelte';
	import OpenReference from '$lib/components/shell/OpenReference.svelte';
	import RefreshControl from '$lib/components/shell/RefreshControl.svelte';
	import Sidebar from '$lib/components/shell/Sidebar.svelte';
	import Toolbar from '$lib/components/shell/Toolbar.svelte';
	import { announceCountChanges } from '$lib/nav/announce.svelte';
	import { copyReference } from '$lib/nav/copy';
	import { currentView } from '$lib/nav/current.svelte';
	import { journey } from '$lib/nav/journey.svelte';
	import { blockLinkMenu } from '$lib/nav/links';
	import { followModality } from '$lib/nav/modality.svelte';
	import { listenForMenuRefresh } from '$lib/api';
	import { listenForDeepLinks } from '$lib/nav/deep-links';
	import { listenForMenu } from '$lib/nav/menu';
	import { manualRefresh } from '$lib/nav/refresh.svelte';
	import { shortcutFor } from '$lib/nav/shortcuts';

	let { children } = $props();

	let focusOpenReference = $state(0);

	// App-wide data: the database's state, and the sidebar's workspaces and count.
	const database = live(() => api.databaseStatus());
	const cards = live(() => api.workspaces());
	const waiting = live(() => api.waitingOnYou());

	// The sidebar's count is announced politely when it changes (FR-015).
	announceCountChanges(
		() => waiting.value?.total,
		(n) => (n === 1 ? '1 entry waiting on you' : `${n} entries waiting on you`)
	);

	let ready = $derived(database.value?.state === 'ready');
	let sidebarWorkspaces = $derived(
		(cards.value?.workspaces ?? []).map((w) => ({ name: w.name, count: w.waiting_on_human }))
	);

	// macOS opened an orcnotes:// reference: route it like the field does (ADR 0009).
	onMount(listenForDeepLinks);
	// Containers that take focus ring only after keyboard input.
	onMount(followModality);
	// The app menu's Refresh (Cmd+R) runs the same manual refresh.
	onMount(() => listenForMenuRefresh(() => void manualRefresh.run()));
	// About, Open Reference, and Copy Link from the app menu do what their
	// shortcuts do in the window.
	onMount(() =>
		listenForMenu({
			// About Orc Notes opens Settings at its About section; Settings… (⌘,) at the top.
			about: () => void goto(resolve('/about'), { state: { section: 'about' } }),
			settings: () => void goto(resolve('/about')),
			'open-reference': () => (focusOpenReference += 1),
			'copy-link': () => {
				if (currentView.target) void copyReference(currentView.target).catch(() => {});
			}
		})
	);

	// Opening a place grows the page out of it, and going back shrinks the
	// page into it and highlights it (FR-033 to FR-035).
	onNavigate(journey.navigating);
	afterNavigate(journey.arrived);

	/** Whether this page is an entry's, where Esc goes back. */
	let onEntry = $derived(page.route.id?.startsWith('/w/[workspace]/entry/[entry]') ?? false);

	function onkeydown(event: KeyboardEvent) {
		if (journey.keydown(event, { onEntry })) return;
		const shortcut = shortcutFor(event);
		if (shortcut === 'open-reference') {
			event.preventDefault();
			focusOpenReference += 1;
		} else if (shortcut === 'refresh') {
			// Never let Cmd+R reload the webview (FR-027).
			event.preventDefault();
			void manualRefresh.run();
		} else if (shortcut === 'copy-link' && currentView.target) {
			event.preventDefault();
			void copyReference(currentView.target).catch(() => {});
		} else if (shortcut === 'settings') {
			// Where there's no app menu, as on Linux, Ctrl+, opens Settings.
			event.preventDefault();
			void goto(resolve('/about'));
		} else if (shortcut === 'close') {
			// Where there's no app menu, as on Linux, Ctrl+W closes the window;
			// the app then hides it to the tray or quits (release-arch-linux FR-019).
			event.preventDefault();
			void getCurrentWindow()
				.close()
				.catch(() => {});
		} else if (shortcut === 'quit') {
			// Where there's no app menu, as on Linux, Ctrl+Q quits.
			event.preventDefault();
			void api.quitApp().catch(() => {});
		}
	}
</script>

<svelte:window {onkeydown} />
<svelte:document onclickcapture={journey.follow} oncontextmenu={blockLinkMenu} />

<AppShell>
	{#snippet sidebar()}
		<Sidebar
			waitingCount={waiting.value?.total ?? 0}
			waitingError={waiting.error?.message ?? null}
			workspaces={sidebarWorkspaces}
		>
			<OpenReference focusRequest={focusOpenReference} />
		</Sidebar>
	{/snippet}
	{#snippet toolbar()}
		<Toolbar>
			{#snippet back()}
				<HistoryControls />
			{/snippet}
			{#snippet crumbs()}
				<Crumbs crumbs={currentView.crumbs} />
			{/snippet}
			{#snippet actions()}
				<RefreshControl />
				{#if currentView.target}
					<CopyLink target={currentView.target} shortcut="Cmd+Shift+C" />
				{/if}
			{/snippet}
		</Toolbar>
	{/snippet}
	{#if database.value && !ready}
		<DatabaseState status={database.value} />
	{:else}
		{@render children()}
	{/if}
</AppShell>

<Announcer />
<Toaster />
