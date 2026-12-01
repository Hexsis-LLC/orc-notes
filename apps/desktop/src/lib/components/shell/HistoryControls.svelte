<!--
	The toolbar's back and forward controls (FR-033): back and forward one
	page in the app, as ⌘[ and ⌘] do. Both always show, dimmed when there's
	nowhere to go, so the breadcrumb beside them starts on the same line on
	every page.
-->
<script lang="ts">
	import { journey } from '$lib/nav/journey.svelte';
	import Icon from '../Icon.svelte';
	import { shortcutText } from '../shortcut';
</script>

<div class="history" role="group" aria-label="History">
	<button
		type="button"
		aria-label="Back"
		title={journey.backLabel
			? `Back to ${journey.backLabel} ${shortcutText('Cmd+[')}`
			: `Back ${shortcutText('Cmd+[')}`}
		disabled={journey.depth === 0}
		onclick={() => journey.back()}
	>
		<Icon name="chevronLeft" />
	</button>
	<button
		type="button"
		aria-label="Forward"
		title={journey.forwardLabel
			? `Forward to ${journey.forwardLabel} ${shortcutText('Cmd+]')}`
			: `Forward ${shortcutText('Cmd+]')}`}
		disabled={!journey.canForward}
		onclick={() => journey.forward()}
	>
		<Icon name="chevronRight" />
	</button>
</div>

<style>
	/* A fixed width, so the breadcrumb after it starts on one line. Leading
	   the toolbar, its first icon, not its button, starts on the gutter; the
	   Menu button leads it while the sidebar is a drawer. */
	.history {
		flex: none;
		display: flex;
		gap: var(--space-1);
	}
	.history:first-child {
		margin-left: calc((var(--control) - 16px) / -2);
	}
	button {
		display: inline-flex;
		align-items: center;
		justify-content: center;
		width: var(--control);
		height: var(--control);
		padding: 0;
		border: 0;
		border-radius: var(--radius-control);
		background: none;
		color: var(--text-2);
		cursor: pointer;
	}
	button:hover:not(:disabled) {
		background: var(--hover);
		color: var(--text);
	}
	button:disabled {
		color: var(--line-2);
		cursor: default;
	}
	button:focus-visible {
		outline: 2px solid var(--accent);
		outline-offset: 1px;
	}
	/* In the narrowest toolbar, Back and Forward close up and take 24 px
	   each, so both stay for the keyboard and the breadcrumb keeps its room
	   (FR-009). */
	@container toolbar (max-width: 399.98px) {
		.history {
			gap: 0;
		}
		button {
			width: calc(var(--control) - var(--space-1));
		}
	}
</style>
