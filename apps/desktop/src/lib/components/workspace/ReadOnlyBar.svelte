<!--
	The bar over another machine's workspace (sync-service FR-030): whose it
	is, that it's read-only here, how current this machine's copy of it is,
	and that its work changes only on its own machine. A stopped copy says
	why, in plain words. A note isn't announced as the route changes, so
	arriving at another machine's workspace says it's read-only there, once
	for each machine, not on each refresh.
-->
<script lang="ts">
	import type { HeldOn } from '$lib/api';
	import RelativeTime from '$lib/format/RelativeTime.svelte';
	import { announceWhileShown } from '$lib/nav/announce.svelte';

	let { held }: { held: HeldOn } = $props();

	announceWhileShown(() => `Read-only on ${held.machine.name}`);
</script>

<div class="bar" role="note" aria-label={`${held.machine.name}'s workspace, read-only`}>
	<span class="machine">{held.machine.name}</span>
	<span class="badge">Read-only</span>
	<span class="detail">
		{#if held.as_of}
			Copy as of <RelativeTime iso={held.as_of} />.
		{:else}
			Copy not updated yet.
		{/if}
		Changes happen on {held.machine.name}.
	</span>
	{#if held.stopped}
		<span class="stopped">This copy stopped: {held.stopped.why}</span>
	{/if}
</div>

<style>
	.bar {
		display: flex;
		flex-wrap: wrap;
		align-items: baseline;
		gap: var(--space-2) var(--space-3);
		padding: var(--space-2) var(--gutter);
		border-bottom: 1px solid var(--accent-line);
		background: var(--accent-soft);
		color: var(--text-2);
		font-size: var(--text-sm, 0.8125rem);
	}
	.machine {
		color: var(--text-1, inherit);
		font-weight: 600;
	}
	.badge {
		padding: 0 var(--space-2);
		border: 1px solid var(--accent-line);
		border-radius: 999px;
		color: var(--accent);
	}
	.stopped {
		flex-basis: 100%;
	}
</style>
