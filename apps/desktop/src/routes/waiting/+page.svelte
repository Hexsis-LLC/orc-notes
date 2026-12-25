<!--
	Waiting on you (FR-015): every entry whose status needs the human, across
	every workspace, grouped by workspace and most recently changed first.
	Each leads with its human note (FR-023), says how long it has waited and
	its deadline (wake-triggers-deadlines FR-027), and opens the entry over its
	place on the map, so Back shows where it sits (FR-033).
-->
<script lang="ts">
	import { resolve } from '$lib/nav/route';
	import { api, ApiError, live } from '$lib/api';
	import CopyLink from '$lib/components/CopyLink.svelte';
	import MachineMark from '$lib/components/MachineMark.svelte';
	import EntryNotes from '$lib/components/entry/EntryNotes.svelte';
	import Icon from '$lib/components/Icon.svelte';
	import StatusGlyph from '$lib/components/StatusGlyph.svelte';
	import Deadline from '$lib/format/Deadline.svelte';
	import RelativeTime from '$lib/format/RelativeTime.svelte';
	import WaitedFor from '$lib/format/WaitedFor.svelte';
	import { setCrumbs } from '$lib/nav/current.svelte';
	import { placeHref } from '$lib/nav/map-place';
	import { placeKey } from '$lib/nav/places';
	import { itemKey, keyFor, localId, nameOf, onMachine } from '$lib/nav/machine';

	// Each entry's body and human note, and each session's harness. One entry
	// that can't be read, such as one deleted since the list was read, says so
	// in its place rather than emptying the page.
	const result = live(async () => {
		const listed = await api.waitingOnYou();
		const groups = await Promise.all(
			listed.workspaces.map(async (group) => {
				const ws = keyFor(group);
				// A shared workspace's entries each name their own machine (sync-service FR-064).
				const machine = group.read_only && !group.parts ? (group.machine?.name ?? null) : null;
				const [detail, items] = await Promise.all([
					api.workspace(ws).catch(() => null),
					Promise.all(
						group.entries.map(async (summary) => {
							const its = itemKey(ws, summary);
							try {
								const [entry, note] = await Promise.all([
									api.entry(its, summary.id),
									summary.has_human_note ? api.humanNote(its, summary.id) : null
								]);
								return {
									its,
									summary,
									body: entry.entry.body,
									note: note?.human_note ?? null,
									unread: null
								};
							} catch (reason) {
								return {
									its,
									summary,
									body: '',
									note: null,
									unread: ApiError.from(reason).message
								};
							}
						})
					)
				]);
				const harnesses = Object.fromEntries(
					(detail?.sessions ?? []).map((s) => [localId(ws, s, s.name), s.harness])
				);
				items.sort((a, b) => b.summary.updated_at.localeCompare(a.summary.updated_at));
				return { workspace: ws, machine, items, harnesses };
			})
		);
		return { total: listed.total, groups };
	});

	setCrumbs(() => [{ label: 'Waiting on you' }]);
</script>

<header class="page">
	<h1>Waiting on you</h1>
	{#if result.value}<span class="n">{result.value.total}</span>{/if}
	<p class="sub">Every entry that needs you, across every workspace</p>
</header>

<div class="waiting">
	{#if result.error && !result.value}
		<p class="none">Couldn't read what's waiting on you: {result.error.message}</p>
	{:else if result.value && result.value.groups.length === 0}
		<p class="none">Nothing is waiting on you.</p>
	{:else if result.value}
		{#each result.value.groups as group (group.workspace)}
			<section aria-labelledby={`ws-${group.workspace}`}>
				<h2 class="group" id={`ws-${group.workspace}`}>
					<Icon name="folder" />
					<a href={resolve('/w/[workspace]', { workspace: group.workspace })}>
						{nameOf(group.workspace)}
					</a>
					{#if group.machine}<span class="machine">On {group.machine}, read-only</span>{/if}
					<span class="n">{group.items.length}</span>
				</h2>
				<ol>
					{#each group.items as { its, summary, body, note, unread } (placeKey(its, summary.id))}
						<li
							data-place={placeKey(its, summary.id)}
							data-place-label={`${summary.id}, ${summary.title}`}
						>
							<article aria-labelledby={`entry-${its}-${summary.id}`}>
								<header class="item">
									<StatusGlyph state="you" />
									<span class="id">{summary.id}</span>
									<h3 id={`entry-${its}-${summary.id}`}>
										<a
											href={resolve('/w/[workspace]/entry/[entry]', {
												workspace: its,
												entry: summary.id
											})}
											data-via={placeHref(its, summary.id, summary.parent)}
										>
											{summary.title}
										</a>
									</h3>
									<!-- How long it has waited, and its deadline when it has one
									     (wake-triggers-deadlines FR-027). -->
									<span class="meta">
										<MachineMark
											item={summary}
										/>{#if summary.workspace && summary.read_only}&nbsp;·{/if}
										{#if summary.merged_into?.changed_since}Changed since merged ·{/if}
										{summary.status} · {summary.session} ·
										{#if summary.waiting_since}
											<WaitedFor since={summary.waiting_since} />
										{:else}
											<RelativeTime iso={summary.updated_at} />
										{/if}
										{#if summary.deadline_at && summary.deadline_state}
											· <Deadline
												at={summary.deadline_at}
												state={summary.deadline_state}
												nearAt={summary.deadline_near_at}
											/>
										{/if}
									</span>
									<CopyLink
										compact
										label={`Copy link to ${summary.id}${onMachine(summary)}`}
										target={{ kind: 'entry', workspace: its, entry: summary.id }}
									/>
								</header>
								{#if unread}
									<p class="unread">Couldn't read this entry: {unread}</p>
								{:else}
									<EntryNotes
										{note}
										{body}
										workspace={its}
										entry={summary.id}
										machine={summary.read_only
											? (summary.machine?.name ?? 'another machine')
											: group.machine}
										session={summary.session}
										harness={group.harnesses[localId(group.workspace, summary, summary.session)] ??
											null}
										level={4}
									/>
								{/if}
							</article>
						</li>
					{/each}
				</ol>
			</section>
		{/each}
	{/if}
</div>

<style>
	/* Another machine's workspace names its machine, quieter than its name
	   (sync-service FR-030). */
	.machine {
		flex: none;
		font: var(--type-meta);
		color: var(--text-3);
	}
	.unread {
		margin: 0;
		color: var(--text-2);
	}
	/* The title and its count keep one line; the line under them wraps
	   below when there's no room beside them (FR-012). */
	.page {
		flex: none;
		display: flex;
		flex-wrap: wrap;
		align-items: baseline;
		column-gap: var(--space-3);
		row-gap: var(--space-1);
		padding: var(--space-5) var(--gutter) var(--space-4);
		border-bottom: 1px solid var(--line);
	}
	h1 {
		margin: 0;
		font: var(--type-title);
		letter-spacing: -0.01em;
		white-space: nowrap;
	}
	.page .n {
		font: var(--type-title);
		color: var(--text-3);
	}
	.page .sub {
		margin: 0;
		color: var(--text-3);
	}
	.waiting {
		flex: 1;
		min-height: 0;
		overflow: auto;
		padding-bottom: var(--space-7);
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
	.group :global(.icon) {
		color: var(--text-3);
	}
	.group a {
		text-decoration: none;
	}
	.group a:hover {
		text-decoration: underline;
		text-underline-offset: 3px;
	}
	.group .n {
		color: var(--text-3);
		font-weight: 400;
	}
	ol {
		list-style: none;
		margin: 0;
		padding: 0;
	}
	li {
		position: relative;
		padding: var(--space-5) var(--gutter);
		border-bottom: 1px solid var(--line);
	}
	article {
		container: item / inline-size;
		max-width: 880px;
		display: flex;
		flex-direction: column;
		gap: var(--space-4);
	}
	/* The title, the meta, and Copy link share a line when there's room. */
	.item {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		column-gap: var(--space-3);
		row-gap: var(--space-1);
		min-width: 0;
	}
	.id {
		font: var(--type-id);
		color: var(--text-3);
	}
	h3 {
		flex: 1 1 12rem;
		margin: 0;
		min-width: 0;
		font: 600 15px/24px var(--font-ui);
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	h3 a {
		text-decoration: none;
	}
	h3 a:hover {
		text-decoration: underline;
		text-underline-offset: 3px;
	}
	.meta {
		flex: 0 1 auto;
		min-width: 0;
		font: var(--type-meta);
		color: var(--text-3);
	}
	/* Narrower, the meta takes a line of its own under the title, starting
	   on the gutter, and Copy link stays on the title's line. */
	@container item (max-width: 719px) {
		.meta {
			order: 1;
			flex-basis: 100%;
		}
	}
	.none {
		margin: var(--space-5) var(--gutter);
		color: var(--text-2);
	}
</style>
