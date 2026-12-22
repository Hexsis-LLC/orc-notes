<!--
	@component
	The workspaces whose sync stopped on this machine, read-only (sync-service
	FR-019, FR-042): each with when, the command an agent starts it again
	with, and the reason under Details.
-->
<script lang="ts">
	import type { StoppedWorkspace } from '$lib/api';
	import ReasonDetails from '$lib/components/sync/ReasonDetails.svelte';
	import RelativeTime from '$lib/format/RelativeTime.svelte';

	let { stopped }: { stopped: StoppedWorkspace[] } = $props();
</script>

<ul aria-label="Workspaces whose sync stopped">
	{#each stopped as stop (stop.gid)}
		<li>
			<p>
				<span class="name">{stop.workspace}</span> stopped syncing here
				<RelativeTime iso={stop.at} />. To start it again, an agent on this machine runs:
			</p>
			<!-- Each word stays whole where it fits, so no line ends inside "--reason". -->
			<code>
				{#each stop.command.split(' ') as word, i (i)}{i > 0 ? ' ' : ''}<span>{word}</span>{/each}
			</code>
			<ReasonDetails why={stop.why} label={`Why the sync of ${stop.workspace} stopped`} />
		</li>
	{/each}
</ul>

<style>
	ul {
		margin: 0;
		padding: 0;
		list-style: none;
	}
	li + li {
		margin-top: var(--space-4);
	}
	p {
		margin: 0;
		text-wrap: pretty;
		overflow-wrap: anywhere;
	}
	.name {
		color: var(--text);
		font-weight: 500;
	}
	code {
		display: block;
		margin-top: var(--space-1);
		font: var(--type-id);
		color: var(--text);
	}
	code span {
		display: inline-block;
		max-width: 100%;
		overflow-wrap: anywhere;
	}
</style>
