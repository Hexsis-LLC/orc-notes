<script lang="ts">
	import '$lib/styles/fonts.css';
	import '$lib/styles/tokens.css';
	import '$lib/styles/base.css';
	import { getCurrentWindow } from '@tauri-apps/api/window';
	import { onMount, tick } from 'svelte';
	import { afterNavigate, goto, onNavigate } from '$app/navigation';
	import { page } from '$app/state';
	import { resolve } from '$lib/nav/route';
	import { api, databaseStateCodes, live } from '$lib/api';
	import Announcer from '$lib/components/Announcer.svelte';
	import Toaster from '$lib/components/shell/Toaster.svelte';
	import DatabaseState from '$lib/components/DatabaseState.svelte';
	import CopyLink from '$lib/components/CopyLink.svelte';
	import ClosePrompt from '$lib/components/shell/ClosePrompt.svelte';
	import AppShell from '$lib/components/shell/AppShell.svelte';
	import HistoryControls from '$lib/components/shell/HistoryControls.svelte';
	import MenuButton from '$lib/components/shell/MenuButton.svelte';
	import Crumbs from '$lib/components/shell/Crumbs.svelte';
	import OpenReference from '$lib/components/shell/OpenReference.svelte';
	import RefreshControl from '$lib/components/shell/RefreshControl.svelte';
	import Sidebar from '$lib/components/shell/Sidebar.svelte';
	import { keyFor } from '$lib/nav/machine';
	import Toolbar from '$lib/components/shell/Toolbar.svelte';
	import { announceCountChanges } from '$lib/nav/announce.svelte';
	import { copyReference } from '$lib/nav/copy';
	import { databaseStandsIn } from '$lib/nav/database-gate';
	import { currentView } from '$lib/nav/current.svelte';
	import { drawer } from '$lib/nav/drawer.svelte';
	import { journey } from '$lib/nav/journey.svelte';
	import { blockLinkMenu } from '$lib/nav/links';
	import { followModality } from '$lib/nav/modality.svelte';
	import { listenForMenuRefresh } from '$lib/api';
	import { listenForDeepLinks } from '$lib/nav/deep-links';
	import { setDeleteFollower, setRenameFollower } from '$lib/api/commands';
	import { followDelete } from '$lib/nav/deleted';
	import { followHarnesses } from '$lib/format/harness.svelte';
	import { followRename } from '$lib/nav/renamed';
	import { listenForMenu } from '$lib/nav/menu';
	import { manualRefresh } from '$lib/nav/refresh.svelte';
	import { shortcutFor } from '$lib/nav/shortcuts';
	import { updateOffer } from '$lib/nav/update-offer.svelte';

	let { children } = $props();

	let focusOpenReference = $state(0);

	/**
	 * Focuses Open reference (Cmd+L). While the sidebar is a drawer, the
	 * drawer opens first, since the field is in it (FR-007).
	 */
	async function openReferenceField() {
		if (drawer.narrow && !drawer.open) {
			drawer.show();
			await tick();
		}
		focusOpenReference += 1;
	}

	/** The toolbar's Menu button: opens the drawer onto Open reference. */
	function toggleDrawer() {
		if (drawer.open) drawer.close(true);
		else void openReferenceField();
	}

	// App-wide data: the database's state, and the sidebar's workspaces and count.
	const database = live(() => api.databaseStatus());
	const cards = live(() => api.workspaces());
	const waiting = live(() => api.waitingOnYou());
	// The other machines' work this machine holds, so the sidebar offers it only then.
	const others = live(() => api.otherMachines());
	// The harnesses' display names, which every screen shows (FR-026).
	followHarnesses();
	// The newer release the last check found, which the sidebar offers above Settings.
	const update = updateOffer();

	// The sidebar's count is announced politely when it changes (FR-015).
	announceCountChanges(
		() => waiting.value?.total,
		(n) => (n === 1 ? '1 entry waiting on you' : `${n} entries waiting on you`)
	);

	// The database screen stands in only for pages that read work, so Add a
	// project and Settings open on a fresh install (issue #214).
	let standsIn = $derived(databaseStandsIn(database.value, page.route.id));
	// Why what's waiting on you couldn't be read, for the sidebar's "?". A
	// database that isn't ready holds nothing to wait on, and its screen says
	// so where work is read.
	let waitingError = $derived(
		waiting.error && !databaseStateCodes.includes(waiting.error.code) ? waiting.error.message : null
	);
	// Each row names its machine while other machines' are listed too:
	// another machine's by name, this machine's as This machine (FR-030).
	let sidebarWorkspaces = $derived.by(() => {
		const all = cards.value?.workspaces ?? [];
		const othersListed = all.some((w) => w.read_only);
		return all.map((w) => ({
			name: keyFor(w),
			label: w.name,
			// A shared workspace is on several machines, and open at any one's part (sync-service FR-064).
			parts: w.parts?.map((part) => keyFor(part)),
			machine: w.parts
				? null
				: w.read_only
					? (w.machine?.name ?? null)
					: othersListed
						? 'This machine'
						: null,
			count: w.waiting_on_human
		}));
	});

	// macOS opened an orcnotes:// reference: route it like the field does (ADR 0009).
	onMount(listenForDeepLinks);
	// Every command's refusal of a workspace's former name goes to one
	// handler, which follows the rename (workspace-rename FR-018).
	setRenameFollower(followRename);
	// And a deleted workspace's goes to one that leaves it for the workspace
	// list (workspace-delete FR-020).
	setDeleteFollower(followDelete);
	// Containers that take focus ring only after keyboard input.
	onMount(followModality);
	// The sidebar is a drawer in a narrow window, and closes when it widens.
	onMount(() => drawer.watch());
	// The app menu's Refresh (Cmd+R) runs the same manual refresh.
	onMount(() => listenForMenuRefresh(() => void manualRefresh.run()));
	// About, Open Reference, and Copy Link from the app menu do what their
	// shortcuts do in the window.
	onMount(() =>
		listenForMenu({
			// About Orc Notes opens Settings at its About section; Settings… (⌘,) at the top.
			about: () => void goto(resolve('/about'), { state: { section: 'about' } }),
			settings: () => void goto(resolve('/about')),
			'open-reference': () => void openReferenceField(),
			'copy-link': () => {
				if (currentView.target) void copyReference(currentView.target).catch(() => {});
			}
		})
	);

	// Opening a place grows the page out of it, and going back shrinks the
	// page into it and highlights it (FR-033 to FR-035).
	onNavigate(journey.navigating);
	afterNavigate(journey.arrived);
	// Following a link in the drawer closes it, leaving focus to the new page.
	afterNavigate(() => drawer.close());

	/** Whether this page is an entry's, where Esc goes back. */
	let onEntry = $derived(page.route.id?.startsWith('/w/[workspace]/entry/[entry]') ?? false);

	function onkeydown(event: KeyboardEvent) {
		// Esc closes the drawer before it does anything else (FR-005).
		if (event.key === 'Escape' && drawer.open) {
			event.preventDefault();
			drawer.close(true);
			return;
		}
		if (journey.keydown(event, { onEntry })) return;
		const shortcut = shortcutFor(event);
		if (shortcut === 'open-reference') {
			event.preventDefault();
			void openReferenceField();
		} else if (shortcut === 'refresh') {
			// Never let Cmd+R reload the webview (FR-027).
			event.preventDefault();
			void manualRefresh.run();
		} else if (shortcut === 'copy-link' && currentView.target) {
			event.preventDefault();
			void copyReference(currentView.target).catch(() => {});
		} else if (shortcut === 'settings') {
			// Where there's no app menu, as on Linux and Windows, Ctrl+, opens Settings.
			event.preventDefault();
			void goto(resolve('/about'));
		} else if (shortcut === 'close') {
			// Where there's no app menu, as on Linux and Windows, Ctrl+W closes the window,
			// which follows the close behaviour: ask, keep running, or quit
			// (close-to-menu-bar FR-003, FR-008).
			event.preventDefault();
			void getCurrentWindow()
				.close()
				.catch(() => {});
		} else if (shortcut === 'quit') {
			// Where there's no app menu, as on Linux and Windows, Ctrl+Q quits.
			event.preventDefault();
			void api.quitApp().catch(() => {});
		}
	}
</script>

<svelte:window {onkeydown} />
<svelte:document onclickcapture={journey.follow} oncontextmenu={blockLinkMenu} />

{#snippet drawerToggle()}
	<MenuButton
		place="drawer"
		open={drawer.open}
		waitingCount={waiting.value?.total ?? 0}
		{waitingError}
		onclick={() => drawer.close(true)}
	/>
{/snippet}

<AppShell>
	{#snippet sidebar()}
		<Sidebar
			toggle={drawer.narrow ? drawerToggle : undefined}
			waitingCount={waiting.value?.total ?? 0}
			{waitingError}
			workspaces={sidebarWorkspaces}
			otherMachines={others.value?.machines.length ?? 0}
			update={update.version}
		>
			<OpenReference focusRequest={focusOpenReference} />
		</Sidebar>
	{/snippet}
	{#snippet toolbar()}
		<Toolbar>
			{#snippet back()}
				{#if drawer.narrow}
					<MenuButton
						place="toolbar"
						open={drawer.open}
						waitingCount={waiting.value?.total ?? 0}
						{waitingError}
						onclick={toggleDrawer}
					/>
				{/if}
				<HistoryControls />
			{/snippet}
			{#snippet crumbs(width: number)}
				<Crumbs crumbs={currentView.crumbs} {width} />
			{/snippet}
			{#snippet actions()}
				<RefreshControl />
				{#if currentView.target}
					<CopyLink target={currentView.target} shortcut="Cmd+Shift+C" />
				{/if}
			{/snippet}
		</Toolbar>
	{/snippet}
	{#if database.value && standsIn}
		<DatabaseState status={database.value} />
	{:else}
		{@render children()}
	{/if}
</AppShell>

<Announcer />
<Toaster />
<!-- Closing the window with the close behaviour set to ask (close-to-menu-bar FR-004). -->
<ClosePrompt />
