<!--
	Copy link: copies the reference the core builds for a target (FR-016).
	The confirmation shows briefly beside the label and is announced.
-->
<script lang="ts">
	import type { ReferenceTarget } from '$lib/api';
	import { copyReference } from '$lib/nav/copy';
	import Icon from './Icon.svelte';
	import Shortcut from './Shortcut.svelte';
	import { shortcutText } from './shortcut';

	let {
		target,
		label = 'Copy link',
		shortcut = null,
		compact = false
	}: {
		target: ReferenceTarget | null;
		label?: string;
		shortcut?: string | null;
		compact?: boolean;
	} = $props();

	let copied = $state(false);
	let timer: ReturnType<typeof setTimeout> | undefined;

	async function copy() {
		if (!target) return;
		try {
			await copyReference(target);
			copied = true;
			clearTimeout(timer);
			timer = setTimeout(() => (copied = false), 1600);
		} catch {
			copied = false;
		}
	}
</script>

<button
	class={['copy', { compact }]}
	type="button"
	onclick={copy}
	disabled={!target}
	aria-label={compact ? label : undefined}
	title={shortcut ? `${label} (${shortcutText(shortcut)})` : label}
>
	<Icon name="link" />
	{#if !compact}
		<span>{copied ? 'Copied' : label}</span>
		{#if shortcut}<Shortcut keys={shortcut} />{/if}
	{/if}
</button>

<style>
	.copy {
		height: var(--control);
		display: inline-flex;
		align-items: center;
		gap: 6px;
		padding: 0 10px;
		border: 1px solid var(--line-2);
		border-radius: var(--radius-control);
		background: var(--bg);
		font-weight: 500;
		cursor: pointer;
		white-space: nowrap;
	}
	.copy:hover:not(:disabled) {
		background: var(--hover);
	}
	.copy:disabled {
		color: var(--text-3);
		cursor: default;
	}
	.compact {
		width: var(--control);
		padding: 0;
		justify-content: center;
		border: 0;
		background: none;
		color: var(--text-3);
	}
	.compact:hover:not(:disabled) {
		background: var(--sel);
		color: var(--text);
	}
	.copy :global(.shortcut) {
		margin-left: 2px;
	}
	/* In a narrow toolbar, Copy link gives up its shortcut hint, then shows
	   its icon alone; both stay in its name (FR-009). */
	@container toolbar (max-width: 599.98px) {
		.copy:not(.compact) :global(.shortcut) {
			position: absolute;
			width: 1px;
			height: 1px;
			margin: -1px;
			overflow: hidden;
			clip-path: inset(50%);
			white-space: nowrap;
		}
	}
	@container toolbar (max-width: 479.98px) {
		.copy:not(.compact) {
			width: var(--control);
			padding: 0;
			justify-content: center;
		}
		.copy:not(.compact) span {
			position: absolute;
			width: 1px;
			height: 1px;
			margin: -1px;
			overflow: hidden;
			clip-path: inset(50%);
			white-space: nowrap;
		}
	}
</style>
