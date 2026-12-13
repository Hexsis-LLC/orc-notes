<!--
	Instructions on one column template (ID, Instruction, Cadence, copy link),
	read-only. Under each instruction's text, a line says which machines it
	applies on and whose it is (sync-service FR-036), led by its harness when
	`withHarness` is set, for a list that mixes harnesses. The row named by `focus`
	is brought into view and focused, for an instruction reference (FR-030):
	by its ID, or by its owning machine's ID and its own,
	`<machine-id>:<id>`, as another machine's reference names it.
-->
<script lang="ts">
	import type { Instruction, MachineRef } from '$lib/api';
	import { cadenceLabel } from '$lib/format/cadence';
	import { harnessName } from '$lib/format/harness.svelte';
	import { scopeLine } from '$lib/format/scope';
	import CopyLink from '../CopyLink.svelte';

	let {
		instructions,
		workspace = null,
		here = null,
		focus = null,
		withHarness = false
	}: {
		instructions: Instruction[];
		workspace?: string | null;
		/** This machine, once it has connected. */
		here?: MachineRef | null;
		focus?: string | null;
		/** Whether each row's scope line names its harness. */
		withHarness?: boolean;
	} = $props();

	function scopeOf(instruction: Instruction): string | null {
		const line = scopeLine(instruction, here);
		if (!withHarness || !instruction.harness) return line;
		return [harnessName(instruction.harness), line].filter(Boolean).join(' · ');
	}

	function focused(instruction: Instruction): boolean {
		const owner = instruction.owner?.id;
		return focus === instruction.id || (!!owner && focus === `${owner}:${instruction.id}`);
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
	{@const scope = scopeOf(instruction)}
	<span class="id">{instruction.id}</span>
	<div class="what">
		<p class="text">{instruction.text}</p>
		{#if scope}<p class="scope">{scope}</p>{/if}
	</div>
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
	.what {
		min-width: 0;
	}
	.text {
		margin: 0;
		max-width: 96ch;
		text-wrap: pretty;
	}
	.scope {
		margin: 2px 0 0;
		font: var(--type-meta);
		color: var(--text-3);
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
		.what {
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
