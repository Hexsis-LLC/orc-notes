<script lang="ts">
	import { resolve } from '$lib/nav/route';
	import { page } from '$app/state';
	import { api, live } from '$lib/api';
	import FilterBar from '$lib/components/entries/FilterBar.svelte';
	import { kanbanColumns } from '$lib/components/entries/kanban';
	import RollupMarks from '$lib/components/entries/RollupMarks.svelte';
	import MachineMark from '$lib/components/MachineMark.svelte';
	import { itemKey } from '$lib/nav/machine';
	import { placeKey } from '$lib/nav/places';
	import { glyphFor } from '$lib/components/entries/state';
	import StatusGlyph from '$lib/components/StatusGlyph.svelte';
	import { getWorkspace } from '$lib/components/workspace/context';
	import { setCrumbs, setCurrentTarget } from '$lib/nav/current.svelte';
	import { filterFromParams } from '$lib/nav/filter';
	import { childrenLineage } from '$lib/nav/lineage';
	import { lineageLinks } from '$lib/nav/lineage-links';

	const workspace = getWorkspace();
	let name = $derived(page.params.workspace ?? '');
	let filter = $derived(filterFromParams(page.url.searchParams));

	const result = live(
		async () => {
			const ws = page.params.workspace ?? '';
			const asked = filterFromParams(page.url.searchParams);
			const [listed, links] = await Promise.all([
				api.entries(ws, asked),
				lineageLinks(ws, asked.parent)
			]);
			return { entries: listed.entries, links };
		},
		{ key: () => page.params.workspace }
	);

	setCurrentTarget(() => ({ kind: 'view', workspace: name, filter }));

	// Kanban of a parent's children is a level inside it (FR-041).
	setCrumbs(() => {
		if (!filter.parent) return null;
		return childrenLineage(name, filter.parent, result.value?.links ?? {}, 'kanban');
	});

	/** Done entries are left out unless Show done (or Show deleted) is on. */
	const hidden = (group: string) => group === 'done' && !filter.all && !filter.deleted;

	let columns = $derived(
		kanbanColumns(result.value?.entries ?? [], workspace.value?.workflows ?? [], filter.workflow)
	);
</script>

<FilterBar
	{filter}
	path={resolve('/w/[workspace]/kanban', { workspace: name })}
	workspace={name}
	pathOf={(workspace) => resolve('/w/[workspace]/kanban', { workspace })}
	sessions={workspace.value?.sessions ?? []}
	workflows={workspace.value?.workflows ?? []}
/>

{#if result.error && !result.value}
	<p class="error">Couldn't read the entries: {result.error.message}</p>
{:else}
	<div class="board">
		{#each columns as column (column.key)}
			<section class="column" aria-labelledby={`column-${column.key}`}>
				<h2 id={`column-${column.key}`}>
					<StatusGlyph state={glyphFor({ needs_human: false, status_group: column.group })} />
					<span>{column.label}</span>
					{#if !hidden(column.group)}<span class="n">{column.entries.length}</span>{/if}
				</h2>
				{#if hidden(column.group)}
					<p class="hint">Hidden. Turn on <b>Show done</b> to list them.</p>
				{:else if column.entries.length === 0}
					<p class="hint">None</p>
				{:else}
					<ol>
						{#each column.entries as entry (placeKey(itemKey(name, entry), entry.id))}
							{@const its = itemKey(name, entry)}
							<li
								data-place={placeKey(its, entry.id)}
								data-place-label={`${entry.id}, ${entry.title}`}
							>
								<a
									class={['card', { you: entry.needs_human }]}
									href={resolve('/w/[workspace]/entry/[entry]', {
										workspace: its,
										entry: entry.id
									})}
									draggable="false"
								>
									<span class="top">
										<span class="id">{entry.id}</span>
										<MachineMark item={entry} />
										{#if entry.merged_into?.changed_since}
											<span class="merged">Changed since merged</span>
										{/if}
										{#if entry.needs_human}<span class="chip">Needs you</span>{/if}
									</span>
									<span class="title">{entry.title}</span>
									<span class="meta">
										<span class="status">
											<StatusGlyph state={glyphFor(entry)} />{entry.status}
										</span>
										<span>{entry.session}</span>
										{#if entry.rollup}
											<!-- A card is one link, so what's inside shows without a list (FR-040). -->
											<RollupMarks
												rollup={entry.rollup}
												workspace={its}
												entry={entry.id}
												interactive={false}
											/>
										{/if}
									</span>
								</a>
							</li>
						{/each}
					</ol>
				{/if}
			</section>
		{/each}
	</div>
{/if}

<style>
	.board {
		flex: 1;
		min-height: 0;
		display: grid;
		grid-auto-flow: column;
		grid-auto-columns: 272px;
		column-gap: var(--space-4);
		padding: var(--space-4) var(--gutter) var(--space-6);
		overflow: auto;
		background: var(--canvas);
	}
	.column {
		display: flex;
		flex-direction: column;
		min-height: 0;
	}
	h2 {
		display: flex;
		flex: none;
		align-items: center;
		gap: var(--space-2);
		height: var(--row);
		margin: 0;
		font: 600 13px/20px var(--font-ui);
	}
	.n {
		color: var(--text-3);
		font-weight: 400;
	}
	ol {
		list-style: none;
		margin: 0;
		padding: 0;
		display: flex;
		flex-direction: column;
		gap: var(--space-2);
	}
	.card {
		display: flex;
		flex-direction: column;
		gap: var(--space-1);
		padding: var(--space-3);
		background: var(--raise);
		border: 1px solid var(--line-2);
		border-radius: var(--radius-card);
		text-decoration: none;
		-webkit-user-drag: none;
	}
	.card:hover {
		border-color: var(--text-3);
	}
	.card.you {
		border-color: var(--accent-line);
		background: var(--accent-soft);
	}
	.top {
		height: 20px;
		display: flex;
		align-items: center;
		gap: var(--space-2);
	}
	.id {
		font: var(--type-id);
		color: var(--text-3);
	}
	.merged {
		flex: none;
		font: var(--type-meta);
		color: var(--text-3);
	}
	.chip {
		flex: none;
		margin-left: auto;
		height: 20px;
		padding: 0 6px;
		border: 1px solid var(--accent-line);
		border-radius: 4px;
		font: 500 12px/18px var(--font-ui);
		color: var(--accent);
	}
	.title {
		font-weight: 500;
		text-wrap: pretty;
	}
	.meta {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: var(--space-2);
		font: var(--type-meta);
		color: var(--text-3);
	}
	.status {
		display: flex;
		align-items: center;
		gap: 6px;
		color: var(--text-2);
	}
	.hint {
		margin: 0;
		font: var(--type-meta);
		color: var(--text-3);
	}
	.hint b {
		color: var(--text-2);
		font-weight: 500;
	}
	.error {
		margin: var(--space-5) var(--gutter);
		color: var(--text-2);
	}
</style>
