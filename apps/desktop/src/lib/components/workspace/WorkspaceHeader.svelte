<!--
	A workspace's header: its name and repository path, the tabs (List, Map,
	Kanban, Activity, Instructions, and a chosen session's Overview, first,
	and Log, last), and its sessions. A shared workspace's also says, under its
	name, which other machines' parts it holds, how old each is, and any that
	stopped or hasn't arrived (sync-service FR-064). Every edge sits on the 24 px gutter, and
	the tabs share the 40 px row.
-->
<script lang="ts">
	import type { Joined, Session, Workspace } from '$lib/api';
	import { filterFromParams, filterToSearch } from '$lib/nav/filter';
	import Icon from '../Icon.svelte';
	import RelativeTime from '$lib/format/RelativeTime.svelte';
	import StoppedCopy from '../sync/StoppedCopy.svelte';
	import SessionsMenu from './SessionsMenu.svelte';
	import ViewMenu from './ViewMenu.svelte';
	import { logPath, overviewPath, tabPath, tabs, tabSearch, type WorkspaceTab } from './views';

	let {
		workspace,
		key,
		sessions,
		current,
		params,
		session,
		parts = [],
		not_here_yet = 0
	}: Joined & {
		workspace: Workspace;
		/** Its key, which every link takes, so another machine's stays on that machine. */
		key: string;
		sessions: Session[];
		current: WorkspaceTab;
		params: URLSearchParams;
		session: string | null;
	} = $props();

	/** The other machines' parts of a shared workspace; this machine's needs no mark. */
	let others = $derived(parts.filter((part) => part.read_only));

	/** Every tab, with where it goes, for the View menu of a narrow header. */
	let viewItems = $derived([
		...(session
			? [
					{
						id: 'overview',
						label: 'Overview',
						icon: 'overview' as const,
						href: overviewPath(key, session)
					}
				]
			: []),
		...tabs.map((tab) => ({
			id: tab.id,
			label: tab.label,
			icon: tab.icon,
			href: tabPath(key, tab.id) + tabSearch(tab.id, params)
		})),
		...(session
			? [{ id: 'log', label: 'Log', icon: 'log' as const, href: logPath(key, session) }]
			: [])
	]);

	/** The current entry view with the session filter set, in its own workspace, or cleared. */
	function filterHref(name: string | null, its: string): string {
		const tab =
			current === 'overview' || current === 'log' || current === 'instructions' ? 'list' : current;
		const filter = { ...filterFromParams(params), session: name ?? undefined };
		// Another machine's workspace has no parent chosen here.
		if (its !== key) filter.parent = undefined;
		if (tab === 'activity') return tabPath(its, tab) + filterToSearch({ session: filter.session });
		return tabPath(its, tab) + filterToSearch(filter);
	}
</script>

<header class="head">
	<div class="title">
		<h1>{workspace.name}</h1>
		{#if workspace.repo_root}<span class="path">{workspace.repo_root}</span>{/if}
	</div>
	{#if others.length > 0 || not_here_yet > 0}
		<ul class="parts" aria-label="Linked machines">
			{#each others as part (`${part.machine?.id}/${part.workspace}`)}
				<li>
					On {part.machine?.name ?? 'another machine'}, read-only,
					{#if part.as_of}as of <RelativeTime iso={part.as_of} />{:else}not updated yet{/if}
				</li>
			{/each}
			{#if not_here_yet > 0}
				<li>
					{not_here_yet === 1
						? "1 more machine's part hasn't arrived here yet"
						: `${not_here_yet} more machines' parts haven't arrived here yet`}
				</li>
			{/if}
		</ul>
		{#each others as part (`${part.machine?.id}/${part.workspace}`)}
			{#if part.stopped}
				<div class="stopped">
					<StoppedCopy
						name={part.machine?.name ?? 'Another machine'}
						seq={part.stopped.seq}
						why={part.stopped.why}
						cause={part.stopped.cause}
					/>
				</div>
			{/if}
		{/each}
	{/if}
	<!-- A chosen session's two tabs make the row wider, so it folds sooner. -->
	<div class={['bar', { 'has-session': !!session }]}>
		<!-- tabPath, overviewPath and logPath resolve each route; the search adds only its filters. -->
		<!-- eslint-disable svelte/no-navigation-without-resolve -->
		<nav class="tabs" aria-label="Views">
			{#if session}
				<a
					class={['tab', { on: current === 'overview' }]}
					href={overviewPath(key, session)}
					aria-current={current === 'overview' ? 'page' : undefined}
				>
					<Icon name="overview" /><span>Overview</span>
				</a>
			{/if}
			{#each tabs as tab (tab.id)}
				<a
					class={['tab', { on: current === tab.id }]}
					href={tabPath(key, tab.id) + tabSearch(tab.id, params)}
					aria-current={current === tab.id ? 'page' : undefined}
				>
					<Icon name={tab.icon} /><span>{tab.label}</span>
				</a>
			{/each}
			{#if session}
				<a
					class={['tab', { on: current === 'log' }]}
					href={logPath(key, session)}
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
			workspace={key}
			selected={session}
			{filterHref}
			overviewHref={(name, its) => overviewPath(its, name)}
			logHref={(name, its) => logPath(its, name)}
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
	/* A shared workspace's other machines, each on one line, side by side when
	   they fit (sync-service FR-064). */
	.parts {
		display: flex;
		flex-wrap: wrap;
		gap: 0 var(--space-4);
		margin: var(--space-1) 0 0;
		padding: 0;
		list-style: none;
		font: var(--type-meta);
		color: var(--text-3);
	}
	.stopped {
		margin-top: var(--space-1);
		font: var(--type-meta);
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
