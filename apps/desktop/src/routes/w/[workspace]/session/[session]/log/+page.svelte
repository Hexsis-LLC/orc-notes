<!--
	A session's Log tab (FR-031): its session log, newest first, each line with
	its text, its time, and the entries it names, linked. Read-only and live;
	older lines load in pages of 100. Copy link copies the session's reference.
-->
<script lang="ts">
	import OnMachine from '$lib/components/OnMachine.svelte';
	import SessionLink from '$lib/components/SessionLink.svelte';
	import { getWorkspace } from '$lib/components/workspace/context';
	import { otherMachine } from '$lib/components/workspace/machines';
	import { resolve } from '$lib/nav/route';
	import { page } from '$app/state';
	import { api, type ReferenceTarget } from '$lib/api';
	import LoadMore from '$lib/components/feed/LoadMore.svelte';
	import { pagedFeed } from '$lib/components/feed/paged.svelte';
	import RelativeTime from '$lib/format/RelativeTime.svelte';
	import { setCurrentTarget } from '$lib/nav/current.svelte';

	let workspace = $derived(page.params.workspace ?? '');
	let session = $derived(page.params.session ?? '');
	const context = getWorkspace();
	/** The other machine it runs on, in a shared workspace (sync-service FR-042). */
	let machine = $derived(otherMachine(context?.value, session));

	const log = pagedFeed({
		key: () => `${page.params.workspace}|${page.params.session}`,
		subject: () => `${page.params.workspace}|${page.params.session}`,
		load: async (before) => {
			const result = await api.sessionLog(
				page.params.workspace ?? '',
				page.params.session ?? '',
				before
			);
			return { items: result.lines, next: result.next_before };
		},
		id: (line) => line.row
	});

	setCurrentTarget((): ReferenceTarget => ({ kind: 'session', workspace, session }));
</script>

<div class="log">
	<div class="logh">
		<h2><SessionLink {workspace} {session} /> log<OnMachine {machine} /></h2>
		<span class="n">
			{log.hasMore || log.items.length === 0
				? 'Newest first'
				: `${log.items.length} ${log.items.length === 1 ? 'line' : 'lines'}, newest first`}
		</span>
	</div>
	{#if log.error && log.items.length === 0}
		<p class="empty">Couldn't read the log: {log.error.message}</p>
	{:else if !log.loading && log.items.length === 0}
		<p class="empty">This session hasn't logged anything yet.</p>
	{:else}
		{#if log.error}
			<p class="stale">
				Couldn't read the latest: {log.error.message} Showing what was read before.
			</p>
		{/if}
		<ol>
			{#each log.items as line (line.row)}
				<li class="row">
					<span class="when"><RelativeTime iso={line.written_at} /></span>
					<p class="text">{line.text}</p>
					<span class="refs">
						{#each line.entries as entry (entry)}
							<a href={resolve('/w/[workspace]/entry/[entry]', { workspace, entry })}>{entry}</a>
						{/each}
					</span>
				</li>
			{/each}
		</ol>
		<LoadMore
			hasMore={log.hasMore}
			loading={log.loadingMore}
			onmore={() => log.loadMore()}
			noun="lines"
			error={log.olderError?.message ?? null}
		/>
	{/if}
</div>

<style>
	.log {
		flex: 1;
		min-height: 0;
		overflow: auto;
		padding-bottom: var(--space-6);
	}
	.logh {
		display: flex;
		align-items: baseline;
		gap: var(--space-3);
		padding: var(--space-4) var(--gutter) var(--space-3);
		border-bottom: 1px solid var(--line);
	}
	h2 {
		margin: 0;
		font: 600 15px/24px var(--font-ui);
	}
	.n {
		font: var(--type-meta);
		color: var(--text-3);
	}
	ol {
		list-style: none;
		margin: 0;
		padding: 0;
	}
	.row {
		display: grid;
		grid-template-columns: 80px minmax(0, 1fr) 144px;
		column-gap: var(--space-4);
		align-items: baseline;
		padding: 10px var(--gutter);
		border-bottom: 1px solid var(--line);
	}
	.row:hover {
		background: var(--hover);
	}
	.when {
		font: var(--type-meta);
		line-height: 20px;
		color: var(--text-3);
	}
	.text {
		margin: 0;
		max-width: 96ch;
		text-wrap: pretty;
	}
	.refs {
		display: flex;
		flex-wrap: wrap;
		justify-content: flex-end;
		gap: var(--space-2);
	}
	.refs a {
		font: 400 12px/20px var(--font-mono);
		color: var(--text-2);
		text-decoration: underline;
		text-decoration-color: var(--line-2);
		text-underline-offset: 3px;
	}
	.refs a:hover {
		color: var(--text);
		text-decoration-color: currentColor;
	}
	.empty {
		margin: var(--space-5) var(--gutter);
		color: var(--text-2);
	}
	.stale {
		margin: var(--space-3) var(--gutter) 0;
		color: var(--text-2);
	}
</style>
