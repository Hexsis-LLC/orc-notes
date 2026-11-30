<!--
	One row of a settings group (FR-036): its label on the left, its value in
	one column every row shares, and its control on the right, with an
	optional note under the value.
-->
<script lang="ts">
	import type { Snippet } from 'svelte';

	let {
		id,
		label,
		value,
		control,
		note
	}: {
		/** The label's id, for a control that names itself by it. */
		id?: string;
		label: string;
		value?: Snippet;
		control?: Snippet;
		note?: Snippet;
	} = $props();
</script>

<div class="row">
	<span class="label" {id}>{label}</span>
	<div class="value">
		{#if value}{@render value()}{/if}
	</div>
	<div class="control">
		{#if control}{@render control()}{/if}
	</div>
	{#if note}<div class="note">{@render note()}</div>{/if}
</div>

<style>
	.row {
		display: grid;
		grid-template-columns: 200px minmax(0, 1fr) auto;
		column-gap: var(--space-4);
		/* A label lines up with the first line of a value that wraps. */
		align-items: baseline;
		min-height: var(--bar);
		align-content: center;
		padding: var(--space-2) var(--space-4);
	}
	.row + :global(.row) {
		border-top: 1px solid var(--line);
	}
	.label {
		color: var(--text);
	}
	.value {
		min-width: 0;
		color: var(--text-2);
	}
	.control {
		display: flex;
		align-items: center;
		justify-content: flex-end;
		gap: var(--space-2);
	}
	/* A switch has no text to share a baseline with; it centres on the row. */
	.control:has(> :global([role='switch'])) {
		align-self: center;
	}
	.note {
		grid-column: 2 / 4;
		margin-top: var(--space-1);
		font: var(--type-meta);
		color: var(--text-3);
		text-wrap: pretty;
	}
</style>
