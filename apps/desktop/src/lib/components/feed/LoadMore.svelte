<!-- The end of a paged feed: loads more on scroll, with a button for the keyboard. -->
<script lang="ts">
	import { loadWhenVisible } from './paged.svelte';

	let { hasMore, loading, onmore }: { hasMore: boolean; loading: boolean; onmore: () => void } =
		$props();
</script>

{#if hasMore}
	<div class="more" {@attach loadWhenVisible(onmore)}>
		<button type="button" disabled={loading} onclick={onmore}>
			{loading ? 'Loading…' : 'Load more'}
		</button>
	</div>
{:else}
	<p class="end">The start of the record.</p>
{/if}

<style>
	.more,
	.end {
		display: flex;
		justify-content: center;
		margin: var(--space-4) 0 0;
	}
	.end {
		font: var(--type-meta);
		color: var(--text-3);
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
