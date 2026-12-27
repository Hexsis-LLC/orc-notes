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
		grid-template-areas:
			'label value control'
			'label note note';
		column-gap: var(--space-4);
		/* A label lines up with the first line of a value that wraps, and one
		   that wraps itself leaves the note right under the value. */
		align-items: baseline;
		min-height: var(--bar);
		align-content: center;
		padding: var(--space-2) var(--space-4);
	}
	.row + :global(.row) {
		border-top: 1px solid var(--line);
	}
	.label {
		grid-area: label;
		color: var(--text);
	}
	.value {
		grid-area: value;
		min-width: 0;
		color: var(--text-2);
	}
	.control {
		grid-area: control;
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
		grid-area: note;
		margin-top: var(--space-1);
		font: var(--type-meta);
		color: var(--text-3);
		text-wrap: pretty;
	}
	/* In a narrow group the label sits above its value, with the control on
	   the label's line at the right, so the value has the row's whole width
	   (FR-019). */
	@container settings-group (max-width: 559.98px) {
		.row {
			grid-template-columns: minmax(0, 1fr) auto;
			grid-template-areas:
				'label control'
				'value value'
				'note note';
		}
		.value:not(:empty) {
			margin-top: var(--space-1);
		}
		/* Two controls or more go under the value, so the label keeps its
		   line. */
		.row:has(.control > :global(:nth-child(2))) {
			grid-template-areas:
				'label label'
				'value value'
				'control control'
				'note note';
		}
		.row:has(.control > :global(:nth-child(2))) .control {
			justify-content: flex-start;
			margin-top: var(--space-2);
		}
	}
</style>
