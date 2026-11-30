<!--
	A workspace's header: its name and repository path, the tabs (List, Map,
	Kanban, Activity, Instructions, and a session's Log), and its sessions.
	Every edge sits on the 24 px gutter, and the tabs share the 40 px row.
-->
<script lang="ts">
	import type { Session, Workspace } from '$lib/api';
	import { filterFromParams, filterToSearch } from '$lib/nav/filter';
	import Icon from '../Icon.svelte';
	import SessionsMenu from './SessionsMenu.svelte';
	import { logPath, tabPath, tabs, tabSearch, type WorkspaceTab } from './views';

	let {
		workspace,
		sessions,
		current,
		params,
		session
	}: {
		workspace: Workspace;
		sessions: Session[];
		current: WorkspaceTab;
		params: URLSearchParams;
		session: string | null;
	} = $props();

	/** The current entry view with the session filter set, or cleared. */
	function filterHref(name: string | null): string {
		const tab = current === 'log' || current === 'instructions' ? 'list' : current;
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
	</div>
	<div class="bar">
		<!-- tabPath and logPath resolve each route; the search adds only its filters. -->
		<!-- eslint-disable svelte/no-navigation-without-resolve -->
		<nav class="tabs" aria-label="Views">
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
		<SessionsMenu
			{sessions}
			selected={session}
			{filterHref}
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
	.title {
		display: flex;
		align-items: baseline;
		gap: var(--space-3);
		min-width: 0;
	}
	h1 {
		margin: 0;
		font: var(--type-title);
		letter-spacing: -0.01em;
	}
	.path {
		font: var(--type-id);
		color: var(--text-3);
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.bar {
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
</style>
