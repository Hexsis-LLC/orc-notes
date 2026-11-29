<script lang="ts">
	import { afterNavigate } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import { api, live } from '$lib/api';
	import WorkspaceHeader from '$lib/components/workspace/WorkspaceHeader.svelte';
	import { setWorkspace } from '$lib/components/workspace/context';
	import { tabFor } from '$lib/components/workspace/views';
	import { setCrumbs } from '$lib/nav/current.svelte';
	import { rememberView } from '$lib/prefs/preferences.svelte';

	let { children } = $props();

	let name = $derived(page.params.workspace ?? '');
	const detail = live(() => api.workspace(page.params.workspace ?? ''));
	setWorkspace(detail);

	let tab = $derived(tabFor(page.route.id));
	let session = $derived(
		tab === 'log' ? (page.params.session ?? null) : page.url.searchParams.get('session')
	);

	// The tabs' breadcrumb; an entry page inside the workspace sets its own.
	// A session's Log tab adds the session's log to it (FR-031).
	setCrumbs(() => {
		if (!tab) return null;
		// A session's or an entry's map sets its own.
		if (page.route.id?.startsWith('/w/[workspace]/map/')) return null;
		const crumbs = [{ label: 'Workspaces', href: resolve('/') }, { label: name }];
		if (tab !== 'log') return crumbs;
		const workspace = { ...crumbs[1], href: resolve('/w/[workspace]', { workspace: name }) };
		return [crumbs[0], workspace, { label: `${page.params.session} log` }];
	});

	// The workspace opens in the view last used here (FR-008).
	afterNavigate(({ to }) => {
		const view = tabFor(to?.route.id ?? null);
		const workspace = to?.params?.workspace;
		if (workspace && (view === 'list' || view === 'map' || view === 'kanban')) {
			rememberView(workspace, view);
		}
	});
</script>

{#if tab && detail.value}
	<WorkspaceHeader
		workspace={detail.value.workspace}
		sessions={detail.value.sessions}
		current={tab}
		params={page.url.searchParams}
		{session}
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
