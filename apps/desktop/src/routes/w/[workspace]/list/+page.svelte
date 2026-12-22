<script lang="ts">
	import { resolve } from '$lib/nav/route';
	import { page } from '$app/state';
	import { api, live } from '$lib/api';
	import EntryRows from '$lib/components/entries/EntryRows.svelte';
	import FilterBar from '$lib/components/entries/FilterBar.svelte';
	import { leadOf } from '$lib/components/entries/lead';
	import { glyphFor, groupLabels, groupOrder } from '$lib/components/entries/state';
	import StatusGlyph from '$lib/components/StatusGlyph.svelte';
	import { getWorkspace } from '$lib/components/workspace/context';
	import { otherMachines } from '$lib/components/workspace/machines';
	import { setCrumbs, setCurrentTarget } from '$lib/nav/current.svelte';
	import { chainTo, childrenLineage, type Link } from '$lib/nav/lineage';
	import { filterFromParams, filterToSearch } from '$lib/nav/filter';

	const workspace = getWorkspace();
	let name = $derived(page.params.workspace ?? '');
	let filter = $derived(filterFromParams(page.url.searchParams));

	// The entries, and the human-note lead of each one needing you (FR-023).
	const result = live(
		async () => {
			const ws = page.params.workspace ?? '';
			const asked = filterFromParams(page.url.searchParams);
			const listed = await api.entries(ws, asked);
			// The default view leaves out done entries, so an empty one says
			// whether the workspace has none at all or only done ones (FR-022).
			const anyDone =
				listed.entries.length === 0 && Object.keys(asked).length === 0
					? (await api.entries(ws, { all: true })).entries.length > 0
					: false;
			const needing = listed.entries.filter((e) => e.needs_human && !e.deleted);
			const notes = await Promise.all(
				needing.filter((e) => e.has_human_note).map((e) => api.humanNote(ws, e.id))
			);
			const leads: Record<string, string> = {};
			for (const e of needing) leads[e.id] = 'No human note yet.';
			for (const n of notes) leads[n.entry] = leadOf(n.human_note) ?? 'No human note yet.';
			// Filtered to a parent's children, the lineage runs up from that parent.
			const parent = page.url.searchParams.get('parent');
			const links: Record<string, Link> = parent
				? Object.fromEntries((await api.entries(ws, { all: true })).entries.map((e) => [e.id, e]))
				: {};
			return { entries: listed.entries, leads, links, anyDone };
		},
		{ key: () => page.params.workspace }
	);

	setCurrentTarget(() => ({ kind: 'view', workspace: name, filter }));

	// The list of a parent's children is a level inside it (FR-041).
	setCrumbs(() => {
		const parent = filter.parent;
		if (!parent) return null;
		const links = result.value?.links ?? {};
		const chain = chainTo(parent, (id) => links[id]);
		return chain.length > 0
			? childrenLineage(name, chain, 'list')
			: [{ label: name }, { label: 'List' }, { id: parent, label: '' }];
	});

	let entries = $derived(result.value?.entries ?? []);
	/** Other machines' sessions here, whose names need room in the Session column (sync-service FR-042). */
	let machines = $derived(otherMachines(workspace.value));
	let needing = $derived(entries.filter((e) => e.needs_human && !e.deleted));
	let groups = $derived(
		groupOrder
			.map((group) => ({ group, entries: entries.filter((e) => e.status_group === group) }))
			.filter((g) => g.entries.length > 0)
	);
	/**
	 * Whether the person's filters narrow the entries, beyond showing done
	 * (`all`) or deleted ones, which only widen what an empty list covered.
	 */
	let narrowed = $derived(Object.keys(filter).some((key) => key !== 'all' && key !== 'deleted'));
</script>

<FilterBar
	{filter}
	path={resolve('/w/[workspace]/list', { workspace: name })}
	sessions={workspace.value?.sessions ?? []}
	workflows={workspace.value?.workflows ?? []}
/>

<div class={['list', { named: Object.keys(machines).length > 0 }]}>
	<div class="head" aria-hidden="true">
		<span>ID</span><span>Title</span><span>Status</span><span class="wide">Workflow</span><span
			class="wide"
		>
			Session
		</span><span class="age">Changed</span><span></span>
	</div>

	{#if result.error && !result.value}
		<p class="empty">Couldn't read the entries: {result.error.message}</p>
	{:else if result.value && entries.length === 0}
		<div class="empty">
			{#if narrowed}
				<p>No entries match these filters.</p>
				<a href={resolve('/w/[workspace]/list', { workspace: name })}>Clear the filters</a>
			{:else if filter.deleted}
				<p>No deleted entries in this workspace.</p>
			{:else if filter.all}
				<p>No entries in this workspace yet.</p>
			{:else if result.value.anyDone}
				<p>Every entry here is done.</p>
				<!-- The list's route, resolved, with the all filter. -->
				<!-- eslint-disable svelte/no-navigation-without-resolve -->
				<a
					href={resolve('/w/[workspace]/list', { workspace: name }) + filterToSearch({ all: true })}
				>
					Show done entries
				</a>
				<!-- eslint-enable svelte/no-navigation-without-resolve -->
			{:else}
				<p>No entries in this workspace yet.</p>
			{/if}
		</div>
	{:else if result.value}
		{#if needing.length > 0}
			<section class="waiting" aria-labelledby="group-you">
				<h2 class="group" id="group-you">
					<StatusGlyph state="you" /><span>Waiting on you</span><span class="n">
						{needing.length}
					</span>
				</h2>
				<EntryRows workspace={name} entries={needing} leads={result.value.leads} {machines} />
			</section>
		{/if}
		{#each groups as { group, entries: rows } (group)}
			<section aria-labelledby={`group-${group}`}>
				<h2 class="group" id={`group-${group}`}>
					<StatusGlyph state={glyphFor({ needs_human: false, status_group: group })} />
					<span>{groupLabels[group]}</span><span class="n">{rows.length}</span>
				</h2>
				<EntryRows workspace={name} entries={rows} {machines} />
			</section>
		{/each}
		{#if !filter.all && !filter.deleted}
			<p class="done">
				<StatusGlyph state="done" /><span>Done</span>
				<span class="hint">Hidden. Turn on <b>Show done</b> to list them.</span>
			</p>
		{/if}
	{/if}
</div>

<style>
	.list {
		/* One column template for every row of the view (NFR-012). */
		--entry-cols: 48px minmax(0, 1fr) 112px 80px 104px 56px var(--control);
		container: entry-list / inline-size;
		flex: 1;
		min-height: 0;
		overflow: auto;
		padding-bottom: var(--space-6);
	}
	/* With another machine's sessions, Session has room for "s1 on Omarchy". */
	.list.named {
		--entry-cols: 48px minmax(0, 1fr) 112px 80px clamp(160px, 20cqi, 208px) 56px var(--control);
	}
	/* Narrow, the list drops Workflow and Session so titles keep their room. */
	@container entry-list (max-width: 760px) {
		.head {
			--entry-cols: 48px minmax(0, 1fr) 112px 56px var(--control);
		}
		.head .wide {
			display: none;
		}
		/* Rows that name machines stack from here, so their header goes. */
		.named .head {
			display: none;
		}
	}
	.head {
		position: sticky;
		top: 0;
		z-index: 2;
		display: grid;
		grid-template-columns: var(--entry-cols);
		column-gap: var(--space-4);
		align-items: center;
		height: 32px;
		padding: 0 var(--gutter);
		background: var(--bg);
		border-bottom: 1px solid var(--line);
		font: 500 12px/16px var(--font-ui);
		color: var(--text-3);
	} /* At a phone's width the rows stack, so the column header goes. */
	@container entry-list (max-width: 479.98px) {
		.head {
			display: none;
		}
	}

	.age {
		text-align: right;
	}
	.group {
		display: flex;
		align-items: center;
		gap: var(--space-2);
		height: var(--row);
		margin: var(--space-4) 0 0;
		padding: 0 var(--gutter);
		font: 600 13px/20px var(--font-ui);
		border-bottom: 1px solid var(--line);
	}
	.n {
		color: var(--text-3);
		font-weight: 400;
	}
	.waiting {
		background: var(--accent-soft);
		border-bottom: 1px solid var(--accent-line);
	}
	.waiting .group {
		margin-top: 0;
		border-color: var(--accent-line);
	}
	.waiting .n {
		color: var(--accent);
	}
	.waiting :global(li:last-child) {
		border-bottom: 0;
	}
	.done {
		display: flex;
		align-items: center;
		gap: var(--space-2);
		height: 48px;
		margin: var(--space-4) 0 0;
		padding: 0 var(--gutter);
		color: var(--text-2);
		font-weight: 600;
	}
	.hint {
		margin-left: var(--space-2);
		font-weight: 400;
		color: var(--text-3);
	}
	.hint b {
		color: var(--text-2);
		font-weight: 500;
	}
	.empty {
		margin: var(--space-5) var(--gutter);
		color: var(--text-2);
	}
	.empty p {
		margin: 0 0 var(--space-1);
	}
</style>
