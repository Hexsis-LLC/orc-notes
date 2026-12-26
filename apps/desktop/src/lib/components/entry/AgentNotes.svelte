<!--
	The agent's notes: an entry's body, behind a collapsible section. It
	starts collapsed when the entry has a human note and expanded when it
	doesn't, so nothing hides behind an empty note (FR-023).
-->
<script lang="ts">
	import Markdown from '$lib/markdown/Markdown.svelte';
	import { splitKey } from '$lib/nav/machine';
	import Icon from '../Icon.svelte';

	let { body, workspace, collapsed }: { body: string; workspace: string; collapsed: boolean } =
		$props();
</script>

<details class="agent" open={!collapsed}>
	<summary>
		<span class="chev"><Icon name="chevronRight" /></span>
		<span class="title">Agent notes</span>
		<span class="meta">{body.trim() ? 'The agent’s Markdown body' : 'Empty'}</span>
	</summary>
	<div class="body">
		{#if body.trim()}
			<Markdown source={body} writtenOn={splitKey(workspace).machine} />
		{:else}
			<p class="empty">The agent hasn't written a body for this entry.</p>
		{/if}
	</div>
</details>

<style>
	.agent {
		border: 1px solid var(--line);
		border-radius: var(--radius-card);
	}
	summary {
		height: var(--bar);
		display: flex;
		align-items: center;
		gap: var(--space-2);
		padding: 0 var(--space-4);
		cursor: pointer;
		list-style: none;
		border-radius: 7px;
	}
	summary::-webkit-details-marker {
		display: none;
	}
	summary:hover {
		background: var(--hover);
	}
	.chev {
		display: flex;
		color: var(--text-3);
		transition: transform var(--fast) var(--ease-out);
	}
	.agent[open] .chev {
		transform: rotate(90deg);
	}
	.title {
		font-weight: 600;
	}
	.meta {
		margin-left: auto;
		font: var(--type-meta);
		color: var(--text-3);
	}
	.body {
		padding: 0 var(--space-4) var(--space-4) 40px;
		color: var(--text-2);
	}
	.empty {
		margin: 0;
		color: var(--text-3);
	}
</style>
