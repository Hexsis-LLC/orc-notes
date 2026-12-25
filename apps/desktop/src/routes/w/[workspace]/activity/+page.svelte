<script lang="ts">
	import { resolve } from '$lib/nav/route';
	import { page } from '$app/state';
	import { api, type ActivityCursor, type ActivityItem } from '$lib/api';
	import { fieldName } from '$lib/components/entry/diff';
	import MachineMark from '$lib/components/MachineMark.svelte';
	import LoadMore from '$lib/components/feed/LoadMore.svelte';
	import { pagedFeed } from '$lib/components/feed/paged.svelte';
	import RelativeTime from '$lib/format/RelativeTime.svelte';
	import { itemKey, localId } from '$lib/nav/machine';
	import { setCurrentTarget } from '$lib/nav/current.svelte';

	let workspace = $derived(page.params.workspace ?? '');

	/** A version, apart from another machine's with the same number (sync-service FR-064). */
	const idOf = (item: ActivityItem) =>
		localId(page.params.workspace ?? '', item, `${item.version_id}`);

	// Every version written in the workspace, newest first, 100 at a time
	// (FR-011). The sessions menu sets `?session=`.
	const feed = pagedFeed<ActivityItem, ActivityCursor>({
		key: () => `${page.params.workspace}|${page.url.searchParams.get('session') ?? ''}`,
		subject: () => page.params.workspace ?? '',
		load: async (before) => {
			const result = await api.activity(page.params.workspace ?? '', {
				session: page.url.searchParams.get('session') ?? undefined,
				before
			});
			return { items: result.items, next: result.next_before };
		},
		id: idOf
	});

	setCurrentTarget(() => ({ kind: 'workspace', workspace }));

	function opens(item: ActivityItem) {
		const { entry, version } = item;
		const its = itemKey(workspace, item);
		return version > 1
			? resolve('/w/[workspace]/entry/[entry]/compare/[range]', {
					workspace: its,
					entry,
					range: `${version - 1}..${version}`
				})
			: resolve('/w/[workspace]/entry/[entry]/version/[n]', { workspace: its, entry, n: '1' });
	}
</script>

<div class="feed">
	<div class="head" aria-hidden="true">
		<span>ID</span><span>Entry</span><span>Changed</span><span class="session">Session</span><span
			class="when"
		>
			When
		</span>
	</div>
	{#if feed.error && feed.items.length === 0}
		<p class="empty">Couldn't read the activity: {feed.error.message}</p>
	{:else if !feed.loading && feed.items.length === 0}
		<p class="empty">No activity yet.</p>
	{:else}
		{#if feed.error}
			<p class="stale">
				Couldn't read the latest: {feed.error.message} Showing what was read before.
			</p>
		{/if}
		<ol>
			{#each feed.items as item (idOf(item))}
				<li class={['row', { theirs: itemKey(workspace, item) !== workspace }]}>
					<span class="id">{item.entry}</span>
					<!-- opens() returns a resolved path. -->
					<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -->
					<a class="title" href={opens(item)}>
						<span class="text">{item.title}</span><span class="v">v{item.version}</span><MachineMark
							{item}
						/>
					</a>
					<span class="clip changed">{item.changed.map(fieldName).join(', ')}</span>
					<span class="clip session">{item.session}</span>
					<span class="when"><RelativeTime iso={item.written_at} short /></span>
				</li>
			{/each}
		</ol>
		<LoadMore
			hasMore={feed.hasMore}
			loading={feed.loadingMore}
			onmore={() => feed.loadMore()}
			noun="changes"
			error={feed.olderError?.message ?? null}
		/>
	{/if}
</div>

<style>
	.feed {
		--activity-cols: 48px minmax(0, 1fr) minmax(0, 224px) 104px 56px;
		container: activity / inline-size;
		flex: 1;
		min-height: 0;
		overflow: auto;
		padding-bottom: var(--space-6);
	}
	.head,
	.row {
		display: grid;
		grid-template-columns: var(--activity-cols);
		column-gap: var(--space-4);
		align-items: center;
		padding: 0 var(--gutter);
		border-bottom: 1px solid var(--line);
	}
	.head {
		position: sticky;
		top: 0;
		z-index: 1;
		height: 32px;
		background: var(--bg);
		font: 500 12px/16px var(--font-ui);
		color: var(--text-3);
	}
	ol {
		list-style: none;
		margin: 0;
		padding: 0;
	}
	.row {
		position: relative;
		height: var(--row);
	}
	.row:hover {
		background: var(--hover);
	}
	.id {
		font: var(--type-id);
		color: var(--text-3);
	}
	.title {
		display: flex;
		align-items: baseline;
		gap: var(--space-2);
		min-width: 0;
		text-decoration: none;
	}
	.title::after {
		content: '';
		position: absolute;
		inset: 0;
	}
	.title:focus-visible {
		outline: none;
	}
	.title:focus-visible::after {
		outline: 2px solid var(--accent);
		outline-offset: -2px;
	}
	.text {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	/* Whose a version is stays whole; the title gives way to it. */
	.title :global(.machine) {
		flex: none;
		max-width: 60%;
	}
	.v {
		flex: none;
		font: var(--type-id);
		color: var(--text-3);
	}
	.clip {
		color: var(--text-2);
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.when {
		text-align: right;
		color: var(--text-3);
	}
	.empty {
		margin: var(--space-5) var(--gutter);
		color: var(--text-2);
	}
	.stale {
		margin: var(--space-3) var(--gutter) 0;
		color: var(--text-2);
	}
	/* Narrow, Session gives way to the title; at a phone's width each row
	   stacks: the ID, title, and when, then what changed and the session
	   (FR-014). */
	@container activity (max-width: 719.98px) {
		.head,
		.row {
			grid-template-columns: 48px minmax(0, 1fr) minmax(0, 160px) 56px;
		}
		.session {
			display: none;
		}
	}
	@container activity (max-width: 519.98px) {
		.head {
			display: none;
		}
		.row {
			height: auto;
			grid-template-columns: 48px minmax(0, 1fr) auto;
			grid-template-areas:
				'id title when'
				'. changed session';
			row-gap: 2px;
			padding-block: var(--space-2);
		}
		.id {
			grid-area: id;
		}
		.title {
			grid-area: title;
		}
		/* Another machine's row says whose it is under its title. */
		.theirs .title {
			flex-wrap: wrap;
			row-gap: 2px;
		}
		.theirs .title :global(.machine) {
			max-width: calc(100% - 48px);
		}
		.when {
			grid-area: when;
		}
		.changed {
			grid-area: changed;
		}
		.session {
			grid-area: session;
			display: block;
			text-align: right;
		}
		.changed,
		.session {
			font: var(--type-meta);
		}
	}
</style>
