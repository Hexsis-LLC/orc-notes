<!--
	The instructions a connect renumbers or renumbered, one `iN → iM` line
	each, behind their count. The list has no upper bound, so it starts
	collapsed, and once opened it shows its lines a batch at a time inside a
	box that scrolls, adding the next batch as its end scrolls into view. A
	button at the end does the same for the keyboard. Showing fewer lines
	never changes what connecting renumbers: that's the whole list the form
	was given.
-->
<script lang="ts">
	import type { Renumbered } from '$lib/api';
	import { loadWhenVisible } from '$lib/components/feed/paged.svelte';
	import Icon from '$lib/components/Icon.svelte';

	const BATCH = 20;

	let {
		id,
		moves,
		done = false
	}: {
		/** The summary's id, for a control it describes. */
		id?: string;
		moves: Renumbered[];
		/** Whether the connect already renumbered them. */
		done?: boolean;
	} = $props();

	let open = $state(false);
	let count = $state(BATCH);
	let shown = $derived(moves.slice(0, count));
	let rest = $derived(Math.min(BATCH, moves.length - shown.length));
	let summary = $derived(
		moves.length === 1
			? `1 instruction ${done ? 'got' : 'gets'} a new number`
			: `${moves.length} instructions ${done ? 'got' : 'get'} new numbers`
	);

	/** Shows the batch after the first `from` lines, once, when its end is in view. */
	function showAfter(from: number) {
		return loadWhenVisible(() => {
			count = Math.max(count, from + BATCH);
		});
	}
</script>

<details class="renumbered" bind:open>
	<summary>
		<span class="chev"><Icon name="chevronRight" /></span>
		<span {id}>{summary}</span>
	</summary>
	{#if open}
		<div class="scroll">
			<ul aria-label="Instructions renumbered on connect">
				{#each shown as moved (moved.from)}
					<li><span class="id">{moved.from}</span> → <span class="id">{moved.to}</span></li>
				{/each}
			</ul>
			{#if rest > 0}
				<div class="more" {@attach showAfter(count)}>
					<button type="button" onclick={() => (count += BATCH)}>Show {rest} more</button>
				</div>
			{/if}
		</div>
	{/if}
</details>

<style>
	summary {
		display: inline-flex;
		align-items: baseline;
		gap: var(--space-1);
		color: var(--text-2);
		cursor: pointer;
		list-style: none;
	}
	summary::-webkit-details-marker {
		display: none;
	}
	summary:hover {
		color: var(--text);
	}
	.chev {
		display: flex;
		align-self: center;
		color: var(--text-3);
		transition: transform var(--fast) var(--ease-out);
	}
	.renumbered[open] .chev {
		transform: rotate(90deg);
	}
	@media (prefers-reduced-motion: reduce) {
		.chev {
			transition: none;
		}
	}
	/* Ten lines and half of the next, which shows the box scrolls. Its lines
	   start under the summary's text, past the 16 px chevron and its gap. */
	.scroll {
		max-height: 210px;
		margin-top: var(--space-1);
		padding-left: calc(16px + var(--space-1));
		overflow-y: auto;
		overscroll-behavior: contain;
	}
	ul {
		margin: 0;
		padding: 0;
		list-style: none;
	}
	.id {
		font: var(--type-id);
		color: var(--text);
	}
	.more {
		padding: var(--space-1) 0;
	}
	button {
		padding: 0;
		border: 0;
		background: none;
		color: var(--text-2);
		font: var(--type-meta);
		text-decoration: underline;
		text-underline-offset: 2px;
		cursor: pointer;
	}
	button:hover {
		color: var(--text);
	}
</style>
