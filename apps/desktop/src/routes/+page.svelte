<script lang="ts">
	import { resolve } from '$app/paths';
	import { api, live } from '$lib/api';
	import CopyLink from '$lib/components/CopyLink.svelte';
	import DataMovedNotice from '$lib/components/DataMovedNotice.svelte';
	import Icon from '$lib/components/Icon.svelte';
	import WorkspaceCard from '$lib/components/WorkspaceCard.svelte';
	import RelativeTime from '$lib/format/RelativeTime.svelte';
	import { setCrumbs } from '$lib/nav/current.svelte';
	import { placeHref } from '$lib/nav/map-place';
	import { placeKey } from '$lib/nav/places';
	import type { Attachment } from 'svelte/attachments';

	setCrumbs(() => [{ label: 'Workspaces' }]);

	const cards = live(() => api.workspaces());
	const waiting = live(() => api.waitingOnYou());
	// The move from OR Notes, said once (rename track FR-005); nothing shows when it can't be read.
	const moved = live(() => api.dataMoveRecord());

	// Where focus goes when the moved-data notice is dismissed.
	let heading: HTMLElement | undefined;
	const keepHeading: Attachment<HTMLElement> = (node) => {
		heading = node;
		return () => {
			heading = undefined;
		};
	};

	let count = $derived(cards.value?.workspaces.length ?? 0);
	let queue = $derived(
		(waiting.value?.workspaces ?? [])
			.flatMap((group) => group.entries.map((entry) => ({ workspace: group.workspace, entry })))
			.sort((a, b) => Date.parse(b.entry.updated_at) - Date.parse(a.entry.updated_at))
	);
</script>

<div class="home">
	<header class="head">
		<h1 tabindex="-1" {@attach keepHeading}>Workspaces</h1>
		{#if cards.value}
			<p class="sub">
				{count}
				{count === 1 ? 'workspace' : 'workspaces'}, most recently active first
			</p>
		{/if}
		<a class="add" href={resolve('/add-project')}><Icon name="plus" />Add a project</a>
	</header>

	{#if moved.value}
		<DataMovedNotice record={moved.value} ondismiss={() => heading?.focus()} />
	{/if}

	<section class="cards" aria-label="Workspaces">
		{#if cards.error && !cards.value}
			<p class="empty">Couldn't read the workspaces: {cards.error.message}</p>
		{:else if cards.value && count === 0}
			<div class="empty">
				<p>No workspaces yet.</p>
				<p class="hint">
					An agent creates one when it runs <code>orcnotes init</code> in a repository, and it shows here
					straight away.
				</p>
				<a class="add first" href={resolve('/add-project')}><Icon name="plus" />Add a project</a>
			</div>
		{:else if cards.value}
			<ol>
				{#each cards.value.workspaces as workspace (workspace.name)}
					<li><WorkspaceCard {workspace} /></li>
				{/each}
			</ol>
		{/if}
	</section>

	<section class="queue" aria-labelledby="queue-title">
		<h2 id="queue-title">
			Waiting on you
			{#if waiting.value}<span class={['n', { none: waiting.value.total === 0 }]}>
					{waiting.value.total}
				</span>{/if}
		</h2>
		{#if waiting.value && queue.length === 0}
			<p class="hint">Nothing needs you right now.</p>
		{:else}
			<ol>
				{#each queue as { workspace, entry } (`${workspace}/${entry.id}`)}
					<!-- Each opens the entry over its place on the map, so Back shows where it is. -->
					<li
						data-place={placeKey(workspace, entry.id)}
						data-place-label={`${entry.id}, ${entry.title}`}
					>
						<a
							class="item"
							href={resolve('/w/[workspace]/entry/[entry]', { workspace, entry: entry.id })}
							data-via={placeHref(workspace, entry.id, entry.parent)}
						>
							<span class="meta">
								<span class="ws">{workspace}</span>
								<span class="id">{entry.id}</span>
								<RelativeTime iso={entry.updated_at} />
							</span>
							<span class="title">{entry.title}</span>
						</a>
						<CopyLink
							compact
							label={`Copy link to ${entry.id}`}
							target={{ kind: 'entry', workspace, entry: entry.id }}
						/>
					</li>
				{/each}
			</ol>
		{/if}
	</section>
</div>

<style>
	.home {
		flex: 1;
		overflow: auto;
		min-height: 0;
		display: grid;
		grid-template-columns: minmax(0, 1fr) 384px;
		grid-template-rows: auto 1fr;
		column-gap: var(--space-7);
		row-gap: var(--space-5);
		padding: var(--space-6) var(--gutter) var(--space-7);
		align-content: start;
	}
	.head {
		grid-column: 1;
		grid-row: 1;
		align-self: baseline;
		display: flex;
		align-items: baseline;
		gap: var(--space-3);
	}
	h1 {
		margin: 0;
		font: var(--type-title);
		letter-spacing: -0.01em;
	}
	h1:focus {
		outline: none;
	}
	h1:focus-visible {
		outline: 2px solid var(--accent);
		outline-offset: 2px;
	}
	.sub {
		margin: 0;
		color: var(--text-3);
	}
	.cards {
		grid-column: 1;
		grid-row: 2;
	}
	ol {
		list-style: none;
		margin: 0;
		padding: 0;
	}
	.cards ol {
		display: flex;
		flex-direction: column;
		gap: var(--space-3);
	}
	/* The queue's heading and list sit in the page grid, so the heading
	   shares the Workspaces title's baseline. */
	.queue {
		display: contents;
	}
	.queue h2 {
		grid-column: 2;
		grid-row: 1;
		margin: 0;
		align-self: baseline;
		display: flex;
		align-items: baseline;
		gap: var(--space-2);
		font: 600 15px/24px var(--font-ui);
	}
	.n {
		color: var(--accent);
		font-weight: 500;
	}
	/* The accent is for what needs you; nothing does. */
	.n.none {
		color: var(--text-3);
	}
	.queue ol,
	.queue > .hint {
		grid-column: 2;
		grid-row: 2;
		align-self: start;
		border-top: 1px solid var(--line);
	}
	.queue li {
		position: relative;
		display: grid;
		grid-template-columns: minmax(0, 1fr) var(--control);
		column-gap: var(--space-2);
		align-items: center;
		border-bottom: 1px solid var(--line);
	}
	.item {
		min-width: 0;
		display: flex;
		flex-direction: column;
		gap: var(--space-1);
		padding: var(--space-3) 0;
		text-decoration: none;
	}
	.item:hover .title {
		text-decoration: underline;
		text-underline-offset: 3px;
		text-decoration-color: var(--line-2);
	}
	.meta {
		display: flex;
		gap: var(--space-2);
		font: var(--type-meta);
		color: var(--text-3);
	}
	.meta :global(time) {
		margin-left: auto;
	}
	.ws {
		color: var(--text-2);
		font-weight: 500;
	}
	.id {
		font-family: var(--font-mono);
	}
	.title {
		font-weight: 500;
	}
	.empty {
		margin: 0;
		padding: var(--space-5);
		border: 1px solid var(--line);
		border-radius: var(--radius-card);
	}
	.empty p {
		margin: 0;
	}
	/* Opens the setup prompt (FR-046): a quiet bordered control, as in Settings. */
	.add {
		margin-left: auto;
		align-self: center;
		display: inline-flex;
		align-items: center;
		gap: 6px;
		height: var(--control);
		padding: 0 10px 0 8px;
		border: 1px solid var(--line-2);
		border-radius: var(--radius-control);
		background: var(--bg);
		color: var(--text);
		font: 500 13px/20px var(--font-ui);
		text-decoration: none;
		white-space: nowrap;
	}
	.add:hover {
		background: var(--hover);
	}
	.add:focus-visible {
		outline: 2px solid var(--accent);
		outline-offset: 2px;
	}
	.add.first {
		margin: var(--space-4) 0 0;
	}
	.hint {
		margin: var(--space-1) 0 0;
		color: var(--text-3);
	}
	code {
		font: var(--type-id);
		color: var(--text);
	}
</style>
