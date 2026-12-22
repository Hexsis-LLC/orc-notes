<!--
	A workspace's header: its name, repository path, and the machines it's
	shared with (sync-service FR-042), the tabs (List, Map,
	Kanban, Activity, Instructions, and a chosen session's Overview, first,
	and Log, last), and its sessions. Every edge sits on the 24 px gutter, and
	the tabs share the 40 px row.
-->
<script lang="ts">
	import type { MachineRef, Session, Workspace } from '$lib/api';
	import { filterFromParams, filterToSearch } from '$lib/nav/filter';
	import Icon from '../Icon.svelte';
	import { otherMachines, sharedWith } from './machines';
	import SessionsMenu from './SessionsMenu.svelte';
	import ViewMenu from './ViewMenu.svelte';
	import { logPath, overviewPath, tabPath, tabs, tabSearch, type WorkspaceTab } from './views';

	let {
		workspace,
		sessions,
		current,
		params,
		session,
		machine = null,
		shared_with = null
	}: {
		workspace: Workspace;
		sessions: Session[];
		current: WorkspaceTab;
		params: URLSearchParams;
		session: string | null;
		/** The machine that holds it, and the others it's shared with. */
		machine?: MachineRef | null;
		shared_with?: MachineRef[] | null;
	} = $props();

	let shared = $derived(sharedWith(shared_with));
	let machines = $derived(otherMachines({ sessions, machine }));

	/** Every tab, with where it goes, for the View menu of a narrow header. */
	let viewItems = $derived([
		...(session
			? [
					{
						id: 'overview',
						label: 'Overview',
						icon: 'overview' as const,
						href: overviewPath(workspace.name, session)
					}
				]
			: []),
		...tabs.map((tab) => ({
			id: tab.id,
			label: tab.label,
			icon: tab.icon,
			href: tabPath(workspace.name, tab.id) + tabSearch(tab.id, params)
		})),
		...(session
			? [{ id: 'log', label: 'Log', icon: 'log' as const, href: logPath(workspace.name, session) }]
			: [])
	]);

	/** The current entry view with the session filter set, or cleared. */
	function filterHref(name: string | null): string {
		const tab =
			current === 'overview' || current === 'log' || current === 'instructions' ? 'list' : current;
		const filter = { ...filterFromParams(params), session: name ?? undefined };
		if (tab === 'activity')
			return tabPath(workspace.name, tab) + filterToSearch({ session: filter.session });
		return tabPath(workspace.name, tab) + filterToSearch(filter);
	}
</script>

<header class="head">
	<div class="title">
		<h1>{workspace.name}</h1>
		{#if workspace.repo_root}<span class="path">{workspace.repo_root}</span>{/if}
		{#if shared}<span class="shared">{shared}</span>{/if}
	</div>
	<!-- A chosen session's two tabs make the row wider, so it folds sooner. -->
	<div class={['bar', { 'has-session': !!session }]}>
		<!-- tabPath, overviewPath and logPath resolve each route; the search adds only its filters. -->
		<!-- eslint-disable svelte/no-navigation-without-resolve -->
		<nav class="tabs" aria-label="Views">
			{#if session}
				<a
					class={['tab', { on: current === 'overview' }]}
					href={overviewPath(workspace.name, session)}
					aria-current={current === 'overview' ? 'page' : undefined}
				>
					<Icon name="overview" /><span>Overview</span>
				</a>
			{/if}
			{#each tabs as tab (tab.id)}
				<a
					class={['tab', { on: current === tab.id }]}
					href={tabPath(workspace.name, tab.id) + tabSearch(tab.id, params)}
					aria-current={current === tab.id ? 'page' : undefined}
				>
					<Icon name={tab.icon} /><span>{tab.label}</span>
				</a>
			{/each}
			{#if session}
				<a
					class={['tab', { on: current === 'log' }]}
					href={logPath(workspace.name, session)}
					aria-current={current === 'log' ? 'page' : undefined}
				>
					<Icon name="log" /><span>Log</span>
				</a>
			{/if}
		</nav>
		<!-- eslint-enable svelte/no-navigation-without-resolve -->
		<div class="view-menu"><ViewMenu items={viewItems} {current} /></div>
		<SessionsMenu
			{sessions}
			{machines}
			selected={session}
			{filterHref}
			overviewHref={(name) => overviewPath(workspace.name, name)}
			logHref={(name) => logPath(workspace.name, name)}
		/>
	</div>
</header>

<style>
	.head {
		flex: none;
		padding: var(--space-5) var(--gutter) 0;
		border-bottom: 1px solid var(--line);
	}
	/* The path wraps below the name when they don't fit on one line. */
	.title {
		display: flex;
		flex-wrap: wrap;
		align-items: baseline;
		column-gap: var(--space-3);
		min-width: 0;
	}
	h1 {
		margin: 0;
		font: var(--type-title);
		letter-spacing: -0.01em;
	}
	.path {
		max-width: 100%;
		font: var(--type-id);
		color: var(--text-3);
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.shared {
		font: var(--type-meta);
		color: var(--text-2);
		overflow-wrap: anywhere;
	}
	/* A container, so the tabs drop their icons, then become the View menu,
	   as the header narrows (FR-013). */
	.bar {
		container: workspace-bar / inline-size;
		height: var(--row);
		margin-top: var(--space-2);
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: var(--space-4);
	}
	.tabs {
		display: flex;
		gap: var(--space-5);
		align-self: stretch;
	}
	.tab {
		display: flex;
		align-items: center;
		gap: 6px;
		color: var(--text-2);
		text-decoration: none;
		border-bottom: 2px solid transparent;
		margin-bottom: -1px;
	}
	.tab:hover {
		color: var(--text);
	}
	.tab.on {
		color: var(--text);
		font-weight: 500;
		border-color: var(--text);
	}
	.view-menu {
		display: none;
	}
	@container workspace-bar (max-width: 679.98px) {
		.tabs {
			gap: var(--space-4);
		}
		.tab :global(.icon) {
			display: none;
		}
	}
	@container workspace-bar (max-width: 499.98px) {
		.tabs {
			display: none;
		}
		.view-menu {
			display: block;
		}
	}
	/* With a session chosen the row holds seven tabs, about 775 px with
	   their icons and 573 px without, so it drops the icons below an 800 px
	   bar and folds into the View menu below 600 px. */
	@container workspace-bar (max-width: 799.98px) {
		.has-session .tabs {
			gap: var(--space-4);
		}
		.has-session .tab :global(.icon) {
			display: none;
		}
	}
	@container workspace-bar (max-width: 599.98px) {
		.has-session .tabs {
			display: none;
		}
		.has-session .view-menu {
			display: block;
		}
	}
</style>
