<!--
	One workspace card (FR-004): its name and repository path, last activity,
	open sessions, and entries waiting on you, with copy link. The whole card
	opens the workspace. Its columns line up with every other card's.
-->
<script lang="ts">
	import { resolve } from '$app/paths';
	import type { WorkspaceCard } from '$lib/api';
	import RelativeTime from '$lib/format/RelativeTime.svelte';
	import CopyLink from './CopyLink.svelte';
	import StatusGlyph from './StatusGlyph.svelte';

	let { workspace }: { workspace: WorkspaceCard } = $props();
</script>

<article class="card">
	<div class="name">
		<h2>
			<a href={resolve('/w/[workspace]', { workspace: workspace.name })}>{workspace.name}</a>
		</h2>
		{#if workspace.repo_root}
			<span class="path">{workspace.repo_root}</span>
		{:else}
			<span class="path none">No repository</span>
		{/if}
	</div>
	<dl class="metrics">
		<div class="metric">
			<dt>Last activity</dt>
			<dd>
				{#if workspace.last_activity_at}
					<RelativeTime iso={workspace.last_activity_at} />
				{:else}
					<span class="zero">None yet</span>
				{/if}
			</dd>
		</div>
		<div class="metric">
			<dt>Open sessions</dt>
			<dd class={{ zero: workspace.open_sessions === 0 }}>{workspace.open_sessions}</dd>
		</div>
		<div class="metric">
			<dt>Waiting on you</dt>
			{#if workspace.waiting_on_human > 0}
				<dd class="you"><StatusGlyph state="you" />{workspace.waiting_on_human}</dd>
			{:else}
				<dd class="zero">0</dd>
			{/if}
		</div>
	</dl>
	<div class="copy">
		<CopyLink
			compact
			label={`Copy link to ${workspace.name}`}
			target={{ kind: 'workspace', workspace: workspace.name }}
		/>
	</div>
</article>

<style>
	/* One row while the name keeps room beside the metrics; then the metrics
	   go under the name and path; at a phone's width they stack as label and
	   value rows (FR-011). The column the cards sit in is their container. */
	.card {
		position: relative;
		display: grid;
		grid-template-columns: minmax(0, 1fr) auto var(--control);
		grid-template-areas: 'name metrics copy';
		column-gap: var(--space-4);
		align-items: start;
		padding: var(--space-4) var(--space-5);
		border: 1px solid var(--line);
		border-radius: var(--radius-card);
	}
	.card:hover {
		border-color: var(--line-2);
	}
	.name {
		grid-area: name;
		display: flex;
		flex-direction: column;
		gap: var(--space-1);
		min-width: 0;
	}
	h2 {
		margin: 0;
		font: var(--type-card);
	}
	h2 a {
		text-decoration: none;
	}
	/* The whole card opens the workspace; Copy link sits above that layer. */
	h2 a::after {
		content: '';
		position: absolute;
		inset: 0;
		border-radius: var(--radius-card);
	}
	h2 a:focus-visible {
		outline: none;
	}
	h2 a:focus-visible::after {
		outline: 2px solid var(--accent);
		outline-offset: 2px;
	}
	.path {
		font: var(--type-id);
		color: var(--text-3);
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.path.none {
		font: var(--type-meta);
	}
	.metrics {
		grid-area: metrics;
		margin: 0;
		display: grid;
		grid-template-columns: repeat(3, 112px);
		column-gap: var(--space-4);
	}
	.metric {
		display: flex;
		flex-direction: column;
		gap: var(--space-1);
	}
	dt {
		font: var(--type-meta);
		color: var(--text-3);
	}
	dd {
		margin: 0;
		display: flex;
		align-items: center;
		gap: 6px;
		font-weight: 500;
	}
	dd.you {
		color: var(--accent);
	}
	.zero {
		color: var(--text-3);
		font-weight: 400;
	}
	.copy {
		grid-area: copy;
		position: relative;
		z-index: 1;
		margin-top: -2px;
	}
	@container cards (max-width: 679.98px) {
		.card {
			grid-template-columns: minmax(0, 1fr) var(--control);
			grid-template-areas:
				'name copy'
				'metrics metrics';
			row-gap: var(--space-4);
		}
		.metrics {
			grid-template-columns: repeat(3, minmax(0, 1fr));
		}
	}
	@container cards (max-width: 399.98px) {
		.metrics {
			grid-template-columns: minmax(0, 1fr);
			row-gap: var(--space-2);
		}
		.metric {
			flex-direction: row;
			justify-content: space-between;
			align-items: baseline;
		}
	}
</style>
