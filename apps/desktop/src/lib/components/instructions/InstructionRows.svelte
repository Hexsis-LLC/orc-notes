<!--
	Instructions on one column template (ID, Instruction, Cadence, copy link),
	read-only. The row named by `focus` is brought into view and focused, for
	an instruction reference (FR-030). Another machine's rows, with `machine`,
	are named by its ID and theirs, `<machine-id>:<id>`, so they never match
	this machine's of the same ID (sync-service FR-030).
-->
<script lang="ts">
	import type { Instruction } from '$lib/api';
	import { cadenceLabel } from '$lib/format/cadence';
	import CopyLink from '../CopyLink.svelte';

	let {
		instructions,
		workspace = null,
		machine = null,
		focus = null
	}: {
		instructions: Instruction[];
		workspace?: string | null;
		machine?: string | null;
		focus?: string | null;
	} = $props();

	function focused(instruction: Instruction): boolean {
		return (machine ? `${machine}:${instruction.id}` : instruction.id) === focus;
	}

	function bringIntoView(row: HTMLElement) {
		row.scrollIntoView({ block: 'center' });
		row.focus({ preventScroll: true });
	}
</script>

<ol class="rows">
	{#each instructions as instruction (instruction.id)}
		{#if focused(instruction)}
			<li class="row focused" tabindex="-1" {@attach bringIntoView}>
				{@render row(instruction)}
			</li>
		{:else}
			<li class="row">{@render row(instruction)}</li>
		{/if}
	{/each}
</ol>

{#snippet row(instruction: Instruction)}
	<span class="id">{instruction.id}</span>
	<p class="text">{instruction.text}</p>
	<span class="cadence">
		<code>{instruction.cadence}</code><span>{cadenceLabel(instruction.cadence)}</span>
	</span>
	<CopyLink
		compact
		label={`Copy link to ${instruction.id}`}
		target={{ kind: 'instruction', workspace, instruction: instruction.id }}
	/>
{/snippet}

<style>
	.rows {
		list-style: none;
		margin: 0;
		padding: 0;
	}
	.row {
		display: grid;
		grid-template-columns: var(--instruction-cols);
		column-gap: var(--space-4);
		align-items: start;
		padding: 10px var(--gutter);
		border-bottom: 1px solid var(--line);
	}
	.row:hover {
		background: var(--hover);
	}
	.row.focused {
		background: var(--sel);
		outline: none;
	}
	.id {
		font: var(--type-id);
		line-height: 20px;
		color: var(--text-3);
	}
	.text {
		margin: 0;
		max-width: 96ch;
		text-wrap: pretty;
	}
	.cadence {
		display: flex;
		flex-direction: column;
	}
	code {
		font: 400 12px/20px var(--font-mono);
		color: var(--text);
	}
	.cadence span {
		font: var(--type-meta);
		color: var(--text-3);
	}
	.row :global(button) {
		margin-top: -4px;
	}
	@container instructions (max-width: 559.98px) {
		.row {
			grid-template-columns: 48px minmax(0, 1fr) var(--control);
			grid-template-areas:
				'id text copy'
				'. cadence cadence';
			row-gap: var(--space-1);
		}
		.id {
			grid-area: id;
		}
		.text {
			grid-area: text;
		}
		.cadence {
			grid-area: cadence;
			flex-direction: row;
			align-items: baseline;
			gap: var(--space-2);
		}
		.row :global(button) {
			grid-area: copy;
		}
	}
</style>
