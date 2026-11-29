<!--
	The toolbar's back control (FR-033): back one page in the app, as ⌘[ does.
	It's off on the first page the app showed.
-->
<script lang="ts">
	import { journey } from '$lib/nav/journey.svelte';
	import Icon from '../Icon.svelte';
	import { shortcutText } from '../shortcut';
</script>

<button
	class="back"
	type="button"
	aria-label="Back"
	title="Back {shortcutText('Cmd+[')}"
	disabled={journey.depth === 0}
	onclick={() => journey.back()}
>
	<Icon name="chevronLeft" />
</button>

<style>
	.back {
		flex: none;
		display: inline-flex;
		align-items: center;
		justify-content: center;
		width: var(--control);
		height: var(--control);
		/* The icon, not the button, starts on the gutter. */
		margin-left: calc((var(--control) - 16px) / -2);
		padding: 0;
		border: 0;
		border-radius: var(--radius-control);
		background: none;
		color: var(--text-2);
		cursor: pointer;
	}
	.back:hover:not(:disabled) {
		background: var(--hover);
		color: var(--text);
	}
	.back:disabled {
		color: var(--line-2);
		cursor: default;
	}
	.back:focus-visible {
		outline: 2px solid var(--accent);
		outline-offset: 1px;
	}
</style>
