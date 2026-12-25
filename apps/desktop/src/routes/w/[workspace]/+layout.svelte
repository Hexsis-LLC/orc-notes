<script lang="ts">
	import { afterNavigate } from '$app/navigation';
	import { page } from '$app/state';
	import { api, live } from '$lib/api';
	import WorkspaceHeader from '$lib/components/workspace/WorkspaceHeader.svelte';
	import { setWorkspace } from '$lib/components/workspace/context';
	import { tabFor, tabs } from '$lib/components/workspace/views';
	import { setCrumbs } from '$lib/nav/current.svelte';
	import { workspaceCrumb } from '$lib/nav/lineage';
	import { keyFor, nameOf } from '$lib/nav/machine';
	import ReadOnlyBar from '$lib/components/workspace/ReadOnlyBar.svelte';
	import { rememberView } from '$lib/prefs/preferences.svelte';

	let { children } = $props();

	let key = $derived(page.params.workspace ?? '');
	let name = $derived(nameOf(key));
	const detail = live(() => api.workspace(page.params.workspace ?? ''), {
		key: () => page.params.workspace
	});
	setWorkspace(detail);

	let tab = $derived(tabFor(page.route.id));
	let session = $derived(
		tab === 'log' || tab === 'overview'
			? (page.params.session ?? null)
			: page.url.searchParams.get('session')
	);

	/**
	 * Whether the view shows a shared workspace's every machine: a session's, a
	 * parent's, an entry's, and the instructions are one machine's (sync-service
	 * FR-064).
	 */
	let joined = $derived(
		detail.value?.parts !== undefined &&
			(tab === 'list' || tab === 'map' || tab === 'kanban' || tab === 'activity') &&
			!page.route.id?.startsWith('/w/[workspace]/map/') &&
			!session &&
			!page.url.searchParams.has('parent')
	);

	// The tabs' lineage: the workspace, then the tab (FR-038); an entry page
	// or a session's or an entry's map sets its own. A session's Log tab
	// names the session's log (FR-031), and its Overview tab its overview
	// (session-overview-harness FR-016).
	setCrumbs(() => {
		if (!tab) return null;
		if (page.route.id?.startsWith('/w/[workspace]/map/')) return null;
		// A list or Kanban filtered to a parent's children sets its own lineage.
		if ((tab === 'list' || tab === 'kanban') && page.url.searchParams.has('parent')) return null;
		if (tab === 'log') return [workspaceCrumb(key), { label: `${page.params.session} log` }];
		if (tab === 'overview')
			return [workspaceCrumb(key), { label: `${page.params.session} overview` }];
		return [workspaceCrumb(key), { label: tabs.find((t) => t.id === tab)?.label ?? tab }];
	});

	// The workspace opens in the view last used here (FR-008).
	afterNavigate(({ to }) => {
		const view = tabFor(to?.route.id ?? null);
		const workspace = to?.params?.workspace;
		if (workspace && (view === 'list' || view === 'map' || view === 'kanban')) {
			rememberView(workspace, view);
		}
	});

	// A shared workspace's view is every part's, so an entry on another machine
	// leads back to it too.
	$effect(() => {
		if (!joined || (tab !== 'list' && tab !== 'map' && tab !== 'kanban')) return;
		for (const part of detail.value?.parts ?? []) rememberView(keyFor(part), tab);
	});
</script>

{#if detail.value?.held_on && !joined}
	<ReadOnlyBar held={detail.value.held_on} />
{/if}
{#if tab && detail.value}
	<WorkspaceHeader
		workspace={detail.value.workspace}
		{key}
		sessions={detail.value.sessions}
		current={tab}
		params={page.url.searchParams}
		{session}
		parts={joined ? detail.value.parts : undefined}
		not_here_yet={joined ? detail.value.not_here_yet : undefined}
	/>
{:else if detail.error && !detail.value}
	<p class="error">Couldn't open {name}: {detail.error.message}</p>
{/if}
<div class="body">
	{@render children()}
</div>

<style>
	.body {
		flex: 1;
		min-height: 0;
		display: flex;
		flex-direction: column;
		overflow: auto;
	}
	.error {
		margin: 0;
		padding: var(--space-5) var(--gutter);
		color: var(--text-2);
	}
</style>
