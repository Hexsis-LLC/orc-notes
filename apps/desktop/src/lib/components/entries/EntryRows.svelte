<!--
	Rows of entries on one column template, so ID, Status, Workflow, Session,
	and Changed line up down the whole list (NFR-012). Each row opens the
	entry, and its copy link copies the entry's reference.
-->
<script lang="ts">
	import { resolve } from '$lib/nav/route';
	import type { EntrySummary } from '$lib/api';
	import RelativeTime from '$lib/format/RelativeTime.svelte';
	import { itemKey, onMachine } from '$lib/nav/machine';
	import { placeKey } from '$lib/nav/places';
	import CopyLink from '../CopyLink.svelte';
	import MachineMark from '../MachineMark.svelte';
	import { levelOf } from '$lib/nav/lineage';
	import RollupMarks from './RollupMarks.svelte';
	import StatusGlyph from '../StatusGlyph.svelte';
	import { glyphFor } from './state';

	let {
		workspace,
		entries,
		leads = {}
	}: {
		workspace: string;
		entries: EntrySummary[];
		/** Each entry's human-note lead by its place key, shown under its title (the Waiting on you band). */
		leads?: Record<string, string>;
	} = $props();
</script>

<ol class="rows">
	{#each entries as entry (placeKey(itemKey(workspace, entry), entry.id))}
		{@const its = itemKey(workspace, entry)}
		{@const place = placeKey(its, entry.id)}
		<li
			class={[
				'row',
				{ lead: leads[place] !== undefined, deleted: entry.deleted, theirs: its !== workspace }
			]}
			data-place={place}
			data-place-label={`${entry.id}, ${entry.title}`}
		>
			<span class="id">{entry.id}</span>
			<span class="main">
				<span class="line">
					<a
						class="title"
						href={resolve('/w/[workspace]/entry/[entry]', { workspace: its, entry: entry.id })}
					>
						{entry.title}
					</a>
					{#if entry.parent}
						<!-- Its parent's children, a level of the list it can step into (FR-041);
						     levelOf resolves the list's route. -->
						<!-- eslint-disable svelte/no-navigation-without-resolve -->
						<a
							class="parent"
							href={levelOf(its, entry.parent, entry.id, 'list')}
							title={`Show what's inside ${entry.parent}`}
						>
							in {entry.parent}
						</a>
						<!-- eslint-enable svelte/no-navigation-without-resolve -->
					{/if}
					{#if entry.rollup}
						<!-- What's inside, above the row's link layer so its list opens (FR-040). -->
						<span class="inside">
							<RollupMarks
								rollup={entry.rollup}
								workspace={its}
								entry={entry.id + onMachine(entry)}
								insideHref={levelOf(its, entry.id, entry.id, 'list')}
							/>
						</span>
					{/if}
					{#if leads[place] === undefined}<MachineMark item={entry} />{/if}
					{#if entry.merged_into?.changed_since}
						<span class="mark">Changed since merged</span>
					{/if}
					{#if entry.needs_human}<span class="you">Needs you</span>{/if}
					{#if entry.deleted}<span class="mark">Deleted</span>{/if}
				</span>
				{#if leads[place]}
					<span class="leadline">
						<MachineMark item={entry} />{#if its !== workspace}&nbsp;·{/if}
						{leads[place]}
					</span>
				{/if}
			</span>
			<span class="status"><StatusGlyph state={glyphFor(entry)} /><span>{entry.status}</span></span>
			<span class="clip wide">{entry.workflow}</span>
			<span class="clip wide">{entry.session}</span>
			<span class="age"><RelativeTime iso={entry.updated_at} short /></span>
			<span class="copy">
				<CopyLink
					compact
					label={`Copy link to ${entry.id}${onMachine(entry)}`}
					target={{ kind: 'entry', workspace: its, entry: entry.id }}
				/>
			</span>
		</li>
	{/each}
</ol>

<style>
	.rows {
		list-style: none;
		margin: 0;
		padding: 0;
	}
	.row {
		position: relative;
		display: grid;
		grid-template-columns: var(--entry-cols);
		column-gap: var(--space-4);
		align-items: center;
		height: var(--row);
		padding: 0 var(--gutter);
		border-bottom: 1px solid var(--line);
	}
	.row:hover {
		background: var(--hover);
	}
	.row.lead {
		height: 56px;
		border-color: var(--accent-line);
	}
	.row.lead:hover {
		background: transparent;
	}
	.id {
		font: var(--type-id);
		color: var(--text-3);
	}
	.main {
		display: flex;
		flex-direction: column;
		min-width: 0;
	}
	.line {
		display: flex;
		align-items: center;
		gap: var(--space-2);
		min-width: 0;
	}
	.title {
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
		text-decoration: none;
	}
	/* The whole row opens the entry; the copy link sits above that layer. */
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
	.lead .title {
		font-weight: 500;
	}
	.lead:hover .title {
		text-decoration: underline;
		text-underline-offset: 3px;
		text-decoration-color: var(--line-2);
	}
	.deleted .title {
		color: var(--text-3);
	}
	.inside {
		position: relative;
		z-index: 1;
		flex: none;
		display: inline-flex;
	}
	/* Whose a row is stays whole; the title gives way to it. */
	.line :global(.machine) {
		flex: none;
		max-width: 60%;
	}
	.parent {
		position: relative;
		z-index: 1;
		text-decoration: none;
		flex: none;
		font: var(--type-id);
		color: var(--text-3);
	}
	.you,
	.mark {
		flex: none;
		height: 20px;
		padding: 0 6px;
		border-radius: 4px;
		font: 500 12px/18px var(--font-ui);
	}
	.you {
		border: 1px solid var(--accent-line);
		color: var(--accent);
	}
	.mark {
		border: 1px solid var(--line-2);
		color: var(--text-3);
	}
	.leadline {
		font: var(--type-meta);
		color: var(--text-2);
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.status {
		display: flex;
		align-items: center;
		gap: 6px;
		min-width: 0;
		color: var(--text-2);
	}
	.clip {
		color: var(--text-2);
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.age {
		text-align: right;
		color: var(--text-3);
	}
	.copy {
		position: relative;
		z-index: 1;
		opacity: 0;
	}
	.row:hover .copy,
	.copy:focus-within {
		opacity: 1;
	}
	/* In a narrow list, Workflow and Session give way to the title (the list
	   page names this container). */
	@container entry-list (max-width: 760px) {
		.row {
			--entry-cols: 48px minmax(0, 1fr) 112px 56px var(--control);
		}
		.wide {
			display: none;
		}
	}
	/* At a phone's width each row stacks: the ID, title, and copy link, then
	   the status and when it changed, under the title (FR-014). */
	@container entry-list (max-width: 479.98px) {
		.row,
		.row.lead {
			height: auto;
			grid-template-columns: 48px minmax(0, 1fr) auto var(--control);
			grid-template-areas:
				'id main main copy'
				'. status age .';
			row-gap: var(--space-1);
			padding-block: var(--space-2);
		}
		/* Another machine's row says whose it is under its title. */
		.theirs:not(.lead) .line {
			flex-wrap: wrap;
		}
		.theirs:not(.lead) .title {
			flex: 0 1 auto;
			max-width: 100%;
		}
		.id {
			grid-area: id;
		}
		.main {
			grid-area: main;
		}
		.status {
			grid-area: status;
			font: var(--type-meta);
		}
		.age {
			grid-area: age;
			font: var(--type-meta);
		}
		.copy {
			grid-area: copy;
		}
	}
</style>
