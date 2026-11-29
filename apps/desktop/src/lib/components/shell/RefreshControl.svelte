<!--
	The toolbar's live status and refresh button (FR-027). "Live" says the
	view updates by itself; the time is when data last arrived. The button
	and Cmd+R re-read the view as a fallback, and the icon turns once.
-->
<script lang="ts">
	import Shortcut from '../Shortcut.svelte';
	import { shortcutText } from '../shortcut';
	import { freshness } from '$lib/api';
	import { manualRefresh } from '$lib/nav/refresh.svelte';
	import Icon from '../Icon.svelte';

	const time = new Intl.DateTimeFormat(undefined, { hour: '2-digit', minute: '2-digit' });
	const full = new Intl.DateTimeFormat(undefined, { dateStyle: 'medium', timeStyle: 'medium' });

	let updated = $derived(freshness.updatedAt);
</script>

<span
	class="live"
	title={updated
		? `Updates live as agents write. Last update ${full.format(updated)}`
		: 'Updates live as agents write.'}
>
	<i aria-hidden="true"></i>
	<span>Live</span>
	{#if updated}<span class="time">updated {time.format(updated)}</span>{/if}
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
	<Shortcut keys="Cmd+R" />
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
	.spin.running {
		animation: turn 600ms var(--ease-out);
	}
	@keyframes turn {
		to {
			transform: rotate(360deg);
		}
	}
</style>
