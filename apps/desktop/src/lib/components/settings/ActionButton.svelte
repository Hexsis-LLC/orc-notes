<!--
	A settings action: a quiet bordered button, or the one primary action in
	text colour. A disabled one names its reason with `describedby`. It
	submits its form when `type` is `submit`.
-->
<script lang="ts">
	import type { Snippet } from 'svelte';

	let {
		type = 'button',
		primary = false,
		danger = false,
		disabled = false,
		describedby,
		title,
		label,
		onclick,
		children
	}: {
		type?: 'button' | 'submit';
		primary?: boolean;
		danger?: boolean;
		disabled?: boolean;
		describedby?: string;
		title?: string;
		/** Its accessible name, when its text alone doesn't say what it acts on. */
		label?: string;
		/** Gets the click, so a caller can hold on to the button, as a dialog's opener. */
		onclick?: (event: MouseEvent & { currentTarget: HTMLButtonElement }) => void;
		children: Snippet;
	} = $props();
</script>

<button
	class={['action', { primary, danger }]}
	{type}
	{disabled}
	{title}
	aria-describedby={describedby}
	aria-label={label}
	{onclick}
>
	{@render children()}
</button>

<style>
	.action {
		flex: none;
		height: var(--control);
		padding: 0 10px;
		border: 1px solid var(--line-2);
		border-radius: var(--radius-control);
		background: var(--bg);
		color: var(--text);
		font: 500 13px/20px var(--font-ui);
		white-space: nowrap;
		cursor: pointer;
	}
	.action:hover:not(:disabled) {
		background: var(--hover);
	}
	/* Dimmed like every unavailable control; its reason is in its description. */
	.action:disabled {
		border-color: var(--line);
		background: transparent;
		color: var(--line-2);
		cursor: default;
	}
	.primary,
	.danger {
		border-color: var(--text);
		background: var(--text);
		color: var(--bg);
	}
	.primary:hover:not(:disabled),
	.danger:hover:not(:disabled) {
		background: var(--text-2);
	}
	.action:focus-visible {
		outline: 2px solid var(--accent);
		outline-offset: 2px;
	}
</style>
