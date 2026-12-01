<!--
	Copy link: copies the reference the core builds for a target (FR-016).
	The confirmation shows briefly beside the label and is announced.
-->
<script lang="ts">
	import type { ReferenceTarget } from '$lib/api';
	import { copyReference } from '$lib/nav/copy';
	import Icon from './Icon.svelte';
	import Shortcut from './Shortcut.svelte';
	import { HINTS_FROM, LABELS_FROM, toolbarWidth } from './shell/toolbar-room';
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

	// In a narrow toolbar the hint, then the label, go from sight; both stay
	// in the button's name (FR-009).
	const room = toolbarWidth();
	let hideHint = $derived(room() < HINTS_FROM);
	let iconOnly = $derived(room() < LABELS_FROM);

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
	class={['copy', { compact, 'icon-only': iconOnly && !compact }]}
	type="button"
	onclick={copy}
	disabled={!target}
	aria-label={compact ? label : undefined}
	title={shortcut ? `${label} (${shortcutText(shortcut)})` : label}
>
	<Icon name="link" />
	{#if !compact}
		<span class={{ 'visually-hidden': iconOnly }}>{copied ? 'Copied' : label}</span>
		{#if shortcut}<span class={['hint', { 'visually-hidden': hideHint }]}>
				<Shortcut keys={shortcut} />
			</span>{/if}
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
	.hint {
		display: inline-flex;
	}
	/* In a narrow toolbar Copy link shows its icon alone, in a square. */
	.icon-only {
		width: var(--control);
		padding: 0;
		justify-content: center;
	}
</style>
