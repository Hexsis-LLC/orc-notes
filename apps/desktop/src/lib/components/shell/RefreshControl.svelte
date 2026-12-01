<!--
	The toolbar's live status and refresh button (FR-027). "Live" says the
	view updates by itself; the time is when data last arrived. When a read on
	screen fails, it says "Not up to date" instead, with the reason, since the
	view keeps showing what it read before. The button
	and Cmd+R re-read the view as a fallback, and the icon turns once.
-->
<script lang="ts">
	import Shortcut from '../Shortcut.svelte';
	import { HINTS_FROM, toolbarWidth } from './toolbar-room';
	import { shortcutText } from '../shortcut';
	import { freshness } from '$lib/api';
	import { manualRefresh } from '$lib/nav/refresh.svelte';
	import Icon from '../Icon.svelte';

	// In a narrow toolbar the hint goes from sight; it stays in the name.
	const room = toolbarWidth();
	let hideHint = $derived(room() < HINTS_FROM);

	const time = new Intl.DateTimeFormat(undefined, { hour: '2-digit', minute: '2-digit' });
	const full = new Intl.DateTimeFormat(undefined, { dateStyle: 'medium', timeStyle: 'medium' });

	let updated = $derived(freshness.updatedAt);
	let title = $derived(
		freshness.failing
			? `Couldn't read the latest: ${freshness.reason}. Showing what was read before.`
			: updated
				? `Updates live as agents write. Last update ${full.format(updated)}`
				: 'Updates live as agents write.'
	);
</script>

<span class={['live', { failing: freshness.failing }]} {title}>
	<i aria-hidden="true"></i>
	{#if freshness.failing}
		<span>Not up to date</span>
	{:else}
		<span>Live</span>
		{#if updated}<span class="time">updated {time.format(updated)}</span>{/if}
	{/if}
</span>

<button
	class="refresh"
	type="button"
	aria-label={`Refresh ${shortcutText('Cmd+R')}`}
	title={`Refresh (${shortcutText('Cmd+R')})`}
	aria-busy={manualRefresh.running}
	onclick={() => manualRefresh.run()}
>
	<span class={['spin', { running: manualRefresh.running }]}><Icon name="refresh" /></span>
	<span class={['hint', { 'visually-hidden': hideHint }]}><Shortcut keys="Cmd+R" /></span>
</button>

<style>
	.live {
		display: flex;
		align-items: center;
		gap: 6px;
		font: var(--type-meta);
		color: var(--text-2);
		white-space: nowrap;
	}
	.live i {
		width: 6px;
		height: 6px;
		border-radius: 50%;
		background: var(--text-2);
	}
	.time {
		color: var(--text-3);
	}
	/* A failed read: the words say so, and the dot takes the accent. */
	.live.failing {
		color: var(--text);
	}
	.live.failing i {
		background: var(--accent);
	}
	.refresh {
		height: var(--control);
		display: inline-flex;
		align-items: center;
		gap: 6px;
		padding: 0 var(--space-2);
		border: 1px solid var(--line-2);
		border-radius: var(--radius-control);
		background: var(--bg);
		color: var(--text-2);
		cursor: pointer;
	}
	.refresh:hover {
		background: var(--hover);
		color: var(--text);
	}
	.spin {
		display: flex;
	}
	/* In a narrow toolbar the status keeps its dot and the button its icon;
	   what they give up stays in their names and titles (FR-009). */
	@container toolbar (max-width: 719.98px) {
		.time {
			display: none;
		}
	}
	.hint {
		display: inline-flex;
	}
	/* In the narrowest toolbar, a live status says nothing the button
	   doesn't; a failing one keeps its accent dot. */
	@container toolbar (max-width: 399.98px) {
		.live span,
		.live:not(.failing) {
			display: none;
		}
		.refresh {
			width: var(--control);
			padding: 0;
			justify-content: center;
		}
	}
	.spin.running {
		animation: turn 600ms var(--ease-out);
	}
	@keyframes turn {
		to {
			transform: rotate(360deg);
		}
	}
</style>
