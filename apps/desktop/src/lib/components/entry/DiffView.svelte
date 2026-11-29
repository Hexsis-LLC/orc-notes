<!-- A line diff: removed lines struck and marked −, added lines tinted and marked +. -->
<script lang="ts">
	import { diffLines } from './diff';

	let { unified, label }: { unified: string | null; label: string } = $props();

	let lines = $derived(diffLines(unified));
</script>

{#if lines.length === 0}
	<p class="same">No change.</p>
{:else}
	<ol class="diff" aria-label={label}>
		{#each lines as line, i (i)}
			<li class={line.kind}>
				<span class="sign" aria-hidden="true">
					{line.kind === 'added' ? '+' : line.kind === 'removed' ? '−' : ''}
				</span>
				<span class="visually-hidden">
					{line.kind === 'added' ? 'Added: ' : line.kind === 'removed' ? 'Removed: ' : ''}
				</span>
				<span class="text">{line.text || ' '}</span>
			</li>
		{/each}
	</ol>
{/if}

<style>
	.diff {
		list-style: none;
		margin: 0;
		padding: var(--space-2) 0;
		border: 1px solid var(--line);
		border-radius: var(--radius-control);
		font: 400 12px/20px var(--font-mono);
		overflow-x: auto;
	}
	li {
		display: grid;
		grid-template-columns: 24px minmax(0, 1fr);
		padding-right: var(--space-3);
	}
	.sign {
		text-align: center;
		color: var(--text-3);
	}
	.text {
		white-space: pre-wrap;
		overflow-wrap: anywhere;
	}
	.same {
		color: var(--text-2);
	}
	.added {
		background: var(--sel);
		color: var(--text);
	}
	.removed {
		color: var(--text-3);
	}
	.removed .text {
		text-decoration: line-through;
		text-decoration-color: var(--line-2);
	}
	p.same {
		margin: 0;
		font: var(--type-base);
		color: var(--text-3);
	}
</style>
