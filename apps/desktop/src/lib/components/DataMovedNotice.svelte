<!--
	Says once, on the workspace list, that the data moved from OR Notes into
	Orc Notes' folder, and where the untouched original is kept (rename track
	FR-005). Dismissing it hides it on this machine; Settings, About, keeps
	saying it. The focused Dismiss button goes with it, so `ondismiss` runs
	first, for the page to move focus somewhere that stays.
-->
<script lang="ts">
	import type { DataMoveRecord } from '$lib/api';
	import { movedNotice } from '$lib/prefs/preferences.svelte';

	let { record, ondismiss }: { record: DataMoveRecord; ondismiss: () => void } = $props();

	function dismiss() {
		ondismiss();
		movedNotice.dismiss(record.moved_at);
	}
</script>

{#if movedNotice.shows(record.moved_at)}
	<section class="moved" aria-labelledby="moved-title">
		<div class="text">
			<h2 id="moved-title">Your OR Notes data is now in Orc Notes</h2>
			<p>
				Orc Notes moved it to its own folder, and the <code>orcnotes</code> CLI reads it there. The
				original is kept, untouched, at <span class="path">{record.backup}</span>. Settings, About,
				shows this too.
			</p>
		</div>
		<button class="dismiss" type="button" onclick={dismiss}> Dismiss </button>
	</section>
{/if}

<style>
	.moved {
		display: flex;
		align-items: flex-start;
		gap: var(--space-4);
		padding: var(--space-3) var(--space-4);
		background: var(--raise);
		border: 1px solid var(--line-2);
		border-radius: var(--radius-card);
	}
	.text {
		flex: 1;
		min-width: 0;
	}
	h2 {
		margin: 0 0 var(--space-1);
		font: var(--type-card);
		color: var(--text);
	}
	p {
		margin: 0;
		color: var(--text-2);
		font: var(--type-base);
	}
	.path,
	code {
		font-family: var(--font-mono);
		overflow-wrap: anywhere;
	}
	.dismiss {
		flex: none;
		height: 28px;
		padding: 0 var(--space-3);
		border: 1px solid var(--line-2);
		border-radius: 4px;
		background: none;
		color: var(--text);
		font: var(--type-base);
		cursor: pointer;
	}
	.dismiss:hover {
		background: var(--hover);
	}
	.dismiss:focus-visible {
		outline: 2px solid var(--accent);
		outline-offset: 1px;
	}
</style>
