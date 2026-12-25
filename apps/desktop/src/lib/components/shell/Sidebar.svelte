<!--
	The app's sidebar: the Open reference field, the main navigation, the
	workspaces, and Settings, with the update the last check found above it,
	on the side surface. 240 px wide unless its handle (SidebarResizer)
	resized it beside the main column.
-->
<script lang="ts">
	import type { Snippet } from 'svelte';
	import { resolve } from '$lib/nav/route';
	import { page } from '$app/state';
	import { drawer } from '$lib/nav/drawer.svelte';
	import SidebarResizer from './SidebarResizer.svelte';
	import Icon from '../Icon.svelte';
	import type { IconName } from '../icons';

	/**
	 * `name` is the workspace's key; `machine` names its machine while other
	 * machines' are listed too: another machine's name, or This machine.
	 * `parts` are the keys a shared workspace opens at, one per machine.
	 */
	type SidebarWorkspace = {
		name: string;
		label?: string;
		parts?: string[];
		machine?: string | null;
		count?: number | null;
	};

	let {
		children,
		toggle,
		waitingCount = 0,
		waitingError = null,
		workspaces = [],
		version = null,
		otherMachines = 0,
		update = null
	}: {
		children?: Snippet;
		/** The drawer's Menu button, while the sidebar is a drawer. */
		toggle?: Snippet;
		waitingCount?: number;
		/** Why Waiting on you couldn't be read, so no count isn't taken for none. */
		waitingError?: string | null;
		workspaces?: SidebarWorkspace[];
		version?: string | null;
		/** How many other machines' work this machine holds; Other machines shows only when some is. */
		otherMachines?: number;
		/** The newer release the last check found, which Settings installs; none when there's nothing to offer. */
		update?: string | null;
	} = $props();

	const always = [
		{ route: '/', label: 'Workspaces', icon: 'workspaces' },
		{ route: '/waiting', label: 'Waiting on you', icon: 'inbox' },
		{ route: '/instructions', label: 'Instructions', icon: 'book' }
	] as const satisfies readonly { route: string; label: string; icon: IconName }[];
	const synced = { route: '/machines', label: 'Other machines', icon: 'laptop' } as const;
	let main = $derived(otherMachines > 0 ? [...always, synced] : always);

	function current(href: string): boolean {
		const path = page.url.pathname;
		return href === '/' ? path === '/' : path === href || path.startsWith(`${href}/`);
	}
</script>

<aside class="side" id="sidebar" aria-label="App">
	<!-- The top band, level with the toolbar, which drags the window. On macOS
	     the traffic lights sit in it and Open reference comes below; elsewhere
	     Open reference sits in it. As a drawer, its Menu button sits where the
	     toolbar's does. -->
	<div class="head" data-tauri-drag-region>
		{#if toggle}<div class="toggle">{@render toggle()}</div>{/if}
		{#if children}<div class="find">{@render children()}</div>{/if}
	</div>

	<nav class="nav" aria-label="Main">
		{#each main as item (item.route)}
			{@const href = resolve(item.route)}
			<a
				class={['item', { on: current(href) }]}
				{href}
				aria-current={current(href) ? 'page' : undefined}
			>
				<Icon name={item.icon} />
				<span class="label">{item.label}</span>
				{#if item.route === '/waiting' && waitingError}
					<span class="unknown" title={`Couldn't read what's waiting on you: ${waitingError}`}>
						?<span class="visually-hidden">&nbsp;couldn't read what's waiting on you</span>
					</span>
				{:else if item.route === '/waiting' && waitingCount > 0}
					<span class="badge">
						{waitingCount}<span class="visually-hidden">&nbsp;waiting on you</span>
					</span>
				{/if}
			</a>
		{/each}
	</nav>

	<div class="heading">
		<h2>Workspaces</h2>
		<!-- Opens the setup prompt for a new project (FR-046). -->
		<a
			class={['add', { on: current(resolve('/add-project')) }]}
			href={resolve('/add-project')}
			aria-label="Add a project"
			title="Add a project"
			aria-current={current(resolve('/add-project')) ? 'page' : undefined}
		>
			<Icon name="plus" />
		</a>
	</div>
	{#if workspaces.length > 0}
		<nav class="nav" aria-label="Workspaces">
			{#each workspaces as workspace (workspace.name)}
				{@const href = resolve('/w/[workspace]', { workspace: workspace.name })}
				{@const on = (workspace.parts ?? [workspace.name]).some((key) =>
					current(resolve('/w/[workspace]', { workspace: key }))
				)}
				<a class={['item', { on }]} {href} aria-current={on ? 'page' : undefined}>
					<Icon name="folder" />
					<span class="label">{workspace.label ?? workspace.name}</span>
					{#if workspace.machine}<span class="machine">{workspace.machine}</span>{/if}
					{#if workspace.count}<span class="count">{workspace.count}</span>{/if}
				</a>
			{/each}
		</nav>
	{/if}

	<div class="foot">
		{#if update}
			<!-- Settings installs it; the sidebar only says it's there. -->
			<a
				class="item update"
				href={resolve('/about')}
				title={`Orc Notes ${update} is available. Settings installs it.`}
			>
				<Icon name="download" />
				<span class="label">Update to {update}</span>
			</a>
		{/if}
		<a
			class={['item', { on: current(resolve('/about')) }]}
			href={resolve('/about')}
			aria-current={current(resolve('/about')) ? 'page' : undefined}
		>
			<Icon name="settings" />
			<span class="label">Settings</span>
			{#if version}<span class="count">v{version}</span>{/if}
		</a>
	</div>
	<!-- Only beside the main column: the drawer keeps its 240 px. -->
	{#if !drawer.narrow}<SidebarResizer />{/if}
</aside>

<style>
	/* A workspace names its machine, quieter than its name (sync-service
	   FR-030). In a narrow sidebar the machine's name gives way first: its
	   shrink factor dwarfs the label's, so it truncates to nothing before the
	   workspace's own name loses a letter. Its 8 px from the name is its own
	   indent, in place of the row's gap, so it goes with it. */
	.machine {
		flex: 0 100000 auto;
		min-width: 0;
		margin-left: calc(-1 * var(--space-2));
		text-indent: var(--space-2);
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
		font: var(--type-meta);
		color: var(--text-3);
	}
	.side {
		display: flex;
		flex-direction: column;
		min-height: 0;
		padding: 0 var(--space-3) var(--space-3);
		background: var(--side);
		border-right: 1px solid var(--line);
	}
	/* The top band, as tall as the toolbar. Open reference (a 32 px field)
	   centres on the toolbar's centre line. */
	.head {
		flex: none;
		display: grid;
		grid-template-columns: auto minmax(0, 1fr);
		grid-template-areas: 'toggle find';
		min-height: var(--titlebar);
	}
	.toggle {
		grid-area: toggle;
		align-self: center;
		margin: 0 var(--space-2) 0 calc(var(--toolbar-start) - var(--space-3));
	}
	.find {
		grid-area: find;
		margin-top: calc((var(--titlebar) - 32px) / 2);
	}
	/* On macOS the band holds the traffic lights, which the system places
	   in it, so Open reference comes below it. */
	:global(:root[data-platform='macos']) .head {
		grid-template-columns: minmax(0, 1fr);
		grid-template-rows: var(--titlebar) auto;
		grid-template-areas: 'toggle' 'find';
	}
	:global(:root[data-platform='macos']) .toggle {
		justify-self: start;
	}
	:global(:root[data-platform='macos']) .find {
		margin-top: 0;
	}
	.nav {
		display: flex;
		flex-direction: column;
		gap: 2px;
		margin-top: var(--space-3);
	}
	.heading {
		display: flex;
		align-items: center;
		justify-content: space-between;
		margin: var(--space-5) 0 0 var(--space-2);
	}
	.heading h2 {
		margin: 0;
		font: 500 12px/16px var(--font-ui);
		color: var(--text-3);
	}
	/* Its glyph ends on the items' right padding, where their counts end. */
	.add {
		display: flex;
		align-items: center;
		justify-content: center;
		width: 20px;
		height: 20px;
		margin-right: 6px;
		border-radius: 4px;
		color: var(--text-3);
	}
	.add:hover,
	.add.on {
		background: var(--hover);
		color: var(--text);
	}
	.add:focus-visible {
		outline: 2px solid var(--accent);
		outline-offset: 1px;
	}
	.heading + .nav {
		margin-top: var(--space-2);
	}
	.item {
		height: var(--control);
		display: flex;
		align-items: center;
		gap: var(--space-2);
		padding: 0 var(--space-2);
		border-radius: var(--radius-control);
		color: var(--text-2);
		text-decoration: none;
	}
	.item:hover {
		background: var(--hover);
		color: var(--text);
	}
	.item.on {
		background: var(--sel);
		color: var(--text);
		font-weight: 500;
	}
	.label {
		flex: 1 1 auto;
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.count {
		color: var(--text-3);
		font: var(--type-meta);
	}
	/* Waiting on you couldn't be read: a quiet mark, not a count of none. */
	.unknown {
		margin-left: auto;
		font: var(--type-meta);
		color: var(--text-3);
	}
	.badge {
		min-width: 20px;
		height: 20px;
		padding: 0 6px;
		border-radius: 10px;
		background: var(--accent);
		color: var(--accent-ink);
		font-weight: 600;
		line-height: 20px;
		text-align: center;
	}
	.foot {
		display: flex;
		flex-direction: column;
		gap: 2px;
		margin-top: auto;
	}
	/* One step brighter than its neighbours, never the accent: it waits for
	   the person, it doesn't need them. */
	.update {
		color: var(--text);
	}
</style>
