<!--
	The end of a paged feed: loads more on scroll, with a button for the
	keyboard. When an older page fails, it says so here, at the end of the
	list, and the button tries again.
-->
<script lang="ts">
	import { loadWhenVisible } from './paged.svelte';

	let {
		hasMore,
		loading,
		onmore,
		noun,
		error = null,
		end = 'The start of the record.'
	}: {
		hasMore: boolean;
		loading: boolean;
		onmore: () => void;
		/** What the feed holds, as in "Couldn't load older lines". */
		noun: string;
		/** Why the last older page failed, or null. */
		error?: string | null;
		/** What the end of the feed says. */
		end?: string;
	} = $props();
</script>

{#if hasMore}
	{#if error}
		<p class="failed">Couldn't load older {noun}: {error}</p>
	{/if}
	<div class="more" {@attach loadWhenVisible(onmore)}>
		<button type="button" disabled={loading} onclick={onmore}>
			{loading ? 'Loading…' : error ? 'Try again' : 'Load more'}
		</button>
	</div>
{:else}
	<p class="end">{end}</p>
{/if}

<style>
	.more,
	.end {
		display: flex;
		justify-content: center;
		margin: var(--space-4) 0 0;
	}
	.end {
		padding: 0 var(--gutter);
		font: var(--type-meta);
		color: var(--text-3);
		text-align: center;
		text-wrap: pretty;
	}
	.failed {
		margin: var(--space-4) var(--gutter) 0;
		color: var(--text-2);
		text-align: center;
	}
	button {
		height: var(--control);
		padding: 0 10px;
		border: 1px solid var(--line-2);
		border-radius: var(--radius-control);
		background: var(--bg);
		font-weight: 500;
		cursor: pointer;
	}
	button:hover:not(:disabled) {
		background: var(--hover);
	}
	button:disabled {
		color: var(--text-3);
	}
</style>
