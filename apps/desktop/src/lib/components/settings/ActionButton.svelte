<!--
	A settings action: a quiet bordered button, or the one primary action in
	text colour. A disabled one names its reason with `describedby`. It
	submits its form when `type` is `submit`. While `busy`, its work runs: it
	turns a spinner before its label and can't be pressed again.
-->
<script lang="ts">
	import type { Snippet } from 'svelte';
	import Icon from '../Icon.svelte';

	let {
		type = 'button',
		primary = false,
		danger = false,
		disabled = false,
		busy = false,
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
		/** Whether the action's work is running. */
		busy?: boolean;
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
	disabled={disabled || busy}
	{title}
	aria-busy={busy}
	aria-describedby={describedby}
	aria-label={label}
	{onclick}
>
	{#if busy}<span class="spinner"><Icon name="refresh" size={14} /></span>{/if}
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
	/* Running work reads in the label's colour, not the dimmed unavailable
	   one: it's busy, not unavailable. Reduced motion stops the turn; the
	   label still says it. */
	.action[aria-busy='true'] {
		color: var(--text-2);
	}
	/* Inline, so the button's baseline stays its label's, which the
	   settings row lines up with its value. */
	.spinner {
		display: inline-flex;
		margin-right: 6px;
		vertical-align: -2px;
		animation: turn 900ms linear infinite;
	}
	@keyframes turn {
		to {
			transform: rotate(360deg);
		}
	}
	.action:focus-visible {
		outline: 2px solid var(--accent);
		outline-offset: 2px;
	}
</style>
