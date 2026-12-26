<!--
	Entry detail (FR-012): the human note first and the agent's notes behind
	it (FR-023), and a side panel with the entry's status, workflow, session,
	links, park and deadline (wake-triggers-deadlines FR-028), merges in a
	shared workspace (sync-service FR-065), attached fog, and times. Opening
	the human-note reference focuses the note (FR-025).
	Show on map opens the map its card is on, centred on it and highlighted
	(FR-033).
-->
<script lang="ts">
	import SessionLink from '../SessionLink.svelte';
	import { api, live, openFailure, type Merge } from '$lib/api';
	import Deadline from '$lib/format/Deadline.svelte';
	import RelativeTime from '$lib/format/RelativeTime.svelte';
	import { now } from '$lib/format/clock.svelte';
	import { exactTime, localDateTime, parkedNow } from '$lib/format/time';
	import { setCrumbs } from '$lib/nav/current.svelte';
	import { chainTo, entryLineage, workspaceCrumb, type Link } from '$lib/nav/lineage';
	import { lastView } from '$lib/prefs/preferences.svelte';
	import { mapPlaceHref } from '$lib/nav/map-place';
	import { itemKey } from '$lib/nav/machine';
	import { placeKey } from '$lib/nav/places';
	import Icon from '../Icon.svelte';
	import { glyphFor, groupLabels } from '../entries/state';
	import StatusGlyph from '../StatusGlyph.svelte';
	import { getWorkspace } from '../workspace/context';
	import EntryNotes from './EntryNotes.svelte';
	import EntryRef from './EntryRef.svelte';
	import FogList from './FogList.svelte';
	import VersionList from './VersionList.svelte';

	let {
		workspace,
		entry,
		focusNote = false
	}: { workspace: string; entry: string; focusNote?: boolean } = $props();

	const context = getWorkspace();

	const data = live(
		async () => {
			const ws = workspace;
			const id = entry;
			const [detail, note, history, all] = await Promise.all([
				api.entry(ws, id),
				api.humanNote(ws, id),
				api.history(ws, id),
				api.entries(ws, { all: true })
			]);
			// Its own machine's: a shared workspace's list holds every machine's (sync-service FR-064).
			const own = all.entries.filter((e) => itemKey(ws, e) === ws);
			const titles = Object.fromEntries(own.map((e) => [e.id, e.title]));
			// Every entry's parent, for the lineage up from this one.
			const links: Record<string, Link> = Object.fromEntries(own.map((e) => [e.id, e]));
			links[detail.entry.id] = detail.entry;
			const wrote = [...history.versions].reverse().find((v) => v.changed.includes('human_note'));
			return {
				...detail,
				note: note.human_note,
				written: wrote ? { version: wrote.version, at: wrote.written_at } : null,
				versions: history.versions,
				titles,
				links
			};
		},
		{ key: () => `${workspace}/${entry}` }
	);

	// The entry's lineage, up through every parent to the view it's shown in
	// (FR-038), even when a link led straight to it.
	setCrumbs(() => {
		const links = data.value?.links;
		if (!links) return [workspaceCrumb(workspace), { id: entry, label: '' }];
		return entryLineage(
			workspace,
			chainTo(entry, (id) => links[id]),
			lastView(workspace)
		);
	});

	let harness = $derived(
		context?.value?.sessions.find(
			(s) => s.name === data.value?.entry.session && itemKey(workspace, s) === workspace
		)?.harness ?? null
	);
</script>

{#if data.error && !data.value}
	<p class="error">{openFailure(entry, data.error)}</p>
{:else if data.value}
	{@const e = data.value.entry}
	<!-- A container, so the details go under the note when there's no room
	     beside it (desktop-layout-linux FR-016). -->
	<div class="entry">
		<div class="detail">
			<div class="main">
				<header>
					<h1><span class="id">{e.id}</span>{e.title}</h1>
					{#if e.deleted}<span class="mark">Deleted</span>{/if}
					{#if !e.deleted}
						<!-- mapPlaceHref resolves the map's route and adds ?focus=. -->
						<!-- eslint-disable svelte/no-navigation-without-resolve -->
						<a
							class="on-map"
							href={mapPlaceHref(workspace, e.id, e.parent)}
							data-show-place={placeKey(workspace, e.id)}
							data-place-label={`${e.id}, ${e.title}`}
						>
							<Icon name="map" />Show on map
						</a>
						<!-- eslint-enable svelte/no-navigation-without-resolve -->
					{/if}
				</header>
				<EntryNotes
					note={data.value.note}
					body={e.body}
					{workspace}
					entry={e.id}
					session={e.session}
					{harness}
					written={data.value.written}
					requested={focusNote}
					focus={focusNote}
				/>
			</div>
			<aside class="side" aria-label="Entry details">
				<dl>
					<div class="kv">
						<dt>Status</dt>
						<dd>
							<StatusGlyph state={glyphFor(e)} /><span>{e.status}</span>
							<span class="sub">
								{[
									groupLabels[e.status_group].toLowerCase() === e.status.toLowerCase()
										? ''
										: groupLabels[e.status_group].toLowerCase(),
									e.needs_human ? 'needs you' : ''
								]
									.filter(Boolean)
									.join(' · ')}
							</span>
						</dd>
					</div>
					<div class="kv">
						<dt>Workflow</dt>
						<dd>{e.workflow}</dd>
					</div>
					<div class="kv">
						<dt>Session</dt>
						<dd><SessionLink {workspace} session={e.session} /></dd>
					</div>
					{#snippet refs(label: string, ids: string[])}
						<div class="kv">
							<dt>{label}</dt>
							<dd class="list">
								{#each ids as id (id)}
									<!-- A link to a merged entry leads to the one that's kept. -->
									{@const kept = data.value?.kept?.[id]}
									{#if kept}
										<EntryRef
											workspace={itemKey(workspace, kept)}
											id={kept.entry}
											title={kept.title}
										/>
									{:else}
										<EntryRef {workspace} {id} title={data.value?.titles[id]} />
									{/if}
								{:else}<span class="none">None</span>{/each}
							</dd>
						</div>
					{/snippet}
					{@render refs('Part of', e.parent ? [e.parent] : [])}
					{@render refs(
						'Children',
						data.value.children.map((c) => c.id)
					)}
					{@render refs('Blocked by', e.blocked_by)}
					{@render refs(
						'Blocks',
						data.value.blocks.map((b) => b.id)
					)}
					{@render refs('Related to', e.related_to)}
					{#snippet merges(label: string, merged: Merge[])}
						<div class="kv">
							<dt>{label}</dt>
							<dd class="list">
								{#each merged as one (one.reference)}
									<div class="merge">
										<EntryRef
											workspace={itemKey(workspace, one)}
											id={one.entry}
											title={one.title}
										/>
										<span class="why">
											On {one.machine?.name ?? 'this machine'}: {one.reason}
											{#if one.changed_since}
												Changed since, so it's listed again.
											{/if}
										</span>
									</div>
								{/each}
							</dd>
						</div>
					{/snippet}
					{#if e.merged}{@render merges('Merged here', e.merged)}{/if}
					{#if e.merged_into}{@render merges('Merged into', [e.merged_into])}{/if}
					<!-- An unfinished entry's park and any entry's deadline, read-only
					     (wake-triggers-deadlines FR-028). -->
					{#if parkedNow(e.parked ?? false, e.revisit_at, now()) && e.status_group !== 'done'}
						<div class="kv">
							<dt>Parked</dt>
							<dd class="list">
								{#if e.revisit_at}
									<span>
										Until <time datetime={e.revisit_at} title={exactTime(e.revisit_at)}>
											{localDateTime(e.revisit_at)}
										</time>
									</span>
								{/if}
								{#if e.wake_on}
									<!-- The words on their own line, so the entry's title keeps the
									     width it has in every other link row. -->
									<span>{e.revisit_at ? 'Or until this finishes:' : 'Until this finishes:'}</span>
									<EntryRef {workspace} id={e.wake_on.entry} title={e.wake_on.title} />
								{/if}
							</dd>
						</div>
						{#if e.park_reason}
							<div class="kv">
								<dt>Park reason</dt>
								<dd>{e.park_reason}</dd>
							</div>
						{/if}
					{/if}
					{#if e.deadline_at && e.deadline_state}
						<div class="kv">
							<dt>Deadline</dt>
							<dd class="list">
								<Deadline
									at={e.deadline_at}
									state={e.deadline_state}
									nearAt={e.deadline_near_at}
									dated
								/>
							</dd>
						</div>
					{/if}
					<div class="kv">
						<dt>Fog</dt>
						<dd><FogList fog={data.value.fog} /></dd>
					</div>
					<div class="kv">
						<dt>Created</dt>
						<dd><RelativeTime iso={e.created_at} /></dd>
					</div>
					<div class="kv">
						<dt>Changed</dt>
						<dd><RelativeTime iso={e.updated_at} /></dd>
					</div>
				</dl>
				<VersionList {workspace} entry={e.id} versions={data.value.versions} current={e.version} />
			</aside>
		</div>
	</div>
{/if}

<style>
	.entry {
		flex: 1;
		min-height: 0;
		display: flex;
		container: entry / inline-size;
	}
	.detail {
		flex: 1;
		min-width: 0;
		min-height: 0;
		display: grid;
		grid-template-columns: minmax(0, 1fr) 344px;
	}
	.main {
		overflow: auto;
		padding: var(--space-5) var(--gutter) var(--space-7);
		display: flex;
		flex-direction: column;
		gap: var(--space-5);
	}
	.main > :global(*) {
		max-width: 720px;
	}
	/* Show on map goes to a line of its own when the title needs the room. */
	header {
		display: flex;
		flex-wrap: wrap;
		align-items: baseline;
		column-gap: var(--space-3);
		row-gap: var(--space-2);
	}
	h1 {
		margin: 0;
		min-width: 0;
		overflow-wrap: anywhere;
		display: flex;
		align-items: baseline;
		gap: var(--space-3);
		font: var(--type-title);
		letter-spacing: -0.01em;
	}
	.id {
		flex: none;
		font: 400 13px/20px var(--font-mono);
		color: var(--text-3);
		letter-spacing: 0;
	}
	.on-map {
		margin-left: auto;
		flex: none;
		align-self: center;
		display: inline-flex;
		align-items: center;
		gap: var(--space-1);
		font: var(--type-meta);
		color: var(--text-2);
		text-decoration: none;
	}
	.on-map:hover {
		color: var(--text);
	}
	.on-map :global(.icon) {
		color: var(--text-3);
	}
	.mark {
		height: 20px;
		padding: 0 6px;
		border: 1px solid var(--line-2);
		border-radius: 4px;
		font: 500 12px/18px var(--font-ui);
		color: var(--text-3);
	}
	.side {
		overflow: auto;
		padding: var(--space-5) var(--gutter);
		background: var(--side);
		border-left: 1px solid var(--line);
	}
	dl {
		margin: 0;
		display: flex;
		flex-direction: column;
	}
	.kv {
		display: grid;
		grid-template-columns: 88px minmax(0, 1fr);
		column-gap: var(--space-3);
		padding: 6px 0;
	}
	dt {
		color: var(--text-3);
	}
	dd {
		margin: 0;
		display: flex;
		align-items: center;
		gap: 6px;
		min-width: 0;
	}
	dd.list {
		flex-direction: column;
		align-items: stretch;
		gap: var(--space-1);
	}
	.merge {
		min-width: 0;
	}
	.why {
		overflow-wrap: anywhere;
		font: var(--type-meta);
		color: var(--text-3);
	}
	.sub {
		margin-left: 2px;
		color: var(--text-3);
	}
	.none {
		color: var(--text-3);
	}

	.error {
		margin: var(--space-5) var(--gutter);
		color: var(--text-2);
	}
	/* Narrow, the page scrolls as one column: the note, then its details. */
	@container entry (max-width: 759.98px) {
		.detail {
			grid-template-columns: minmax(0, 1fr);
			align-content: start;
			overflow: auto;
		}
		.main,
		.side {
			overflow: visible;
		}
		.side {
			border-left: 0;
			border-top: 1px solid var(--line);
		}
	}
</style>
