<!--
	The reference generated from a workspace's live workflows (FR-029): each
	workflow's statuses in order with their status groups and needing-you
	marks, and its transitions.
-->
<script lang="ts">
	import type { Workflow } from '$lib/api';
	import { glyphFor, groupLabels } from '../entries/state';
	import Icon from '../Icon.svelte';
	import StatusGlyph from '../StatusGlyph.svelte';

	let { workflows }: { workflows: Workflow[] } = $props();
</script>

<div class="grid">
	{#each workflows as workflow (workflow.name)}
		<section class="workflow" aria-labelledby={`workflow-${workflow.name}`}>
			<h3 id={`workflow-${workflow.name}`}>
				<span class="name">{workflow.name}</span><span class="n">
					{workflow.statuses.length} statuses
				</span>
			</h3>
			<table>
				<thead>
					<tr>
						<th scope="col">Status</th><th scope="col" class="g">Group</th><th
							scope="col"
							class="y"
						>
							Needs you
						</th>
					</tr>
				</thead>
				<tbody>
					{#each workflow.statuses as status (status.name)}
						<tr>
							<td>
								<span class="status">
									<StatusGlyph
										state={glyphFor({
											needs_human: status.needs_human,
											status_group: status.group
										})}
									/>{status.name}
								</span>
							</td>
							<td>{groupLabels[status.group]}</td>
							<td class={status.needs_human ? 'yes' : 'no'}>{status.needs_human ? 'Yes' : 'No'}</td>
						</tr>
					{/each}
				</tbody>
			</table>
			<h4>Transitions</h4>
			{#if workflow.transitions.length === 0}
				<p class="none">Any status can move to any other.</p>
			{:else}
				<ul>
					{#each workflow.transitions as transition (`${transition.from ?? '*'}->${transition.to}`)}
						<li>
							<span class={{ any: transition.from === null }}>
								{transition.from ?? 'Any status'}
							</span>
							<Icon name="arrowRight" />
							<span>{transition.to}</span>
						</li>
					{/each}
				</ul>
			{/if}
		</section>
	{/each}
</div>

<style>
	.grid {
		display: grid;
		/* As many columns as fit, at least 280 px each: one at a phone's width. */
		grid-template-columns: repeat(auto-fill, minmax(280px, 1fr));
		column-gap: var(--space-6);
		row-gap: var(--space-5);
		padding: var(--space-4) var(--gutter) 0;
	}
	h3 {
		margin: 0;
		display: flex;
		align-items: baseline;
		gap: var(--space-2);
		font: 400 13px/20px var(--font-mono);
	}
	.n {
		font: var(--type-meta);
		color: var(--text-3);
	}
	table {
		width: 100%;
		margin-top: var(--space-2);
		border-collapse: collapse;
		table-layout: fixed;
	}
	th {
		padding: 6px 0;
		border-bottom: 1px solid var(--line);
		text-align: left;
		font: 500 12px/16px var(--font-ui);
		color: var(--text-3);
	}
	.g {
		width: 96px;
	}
	.y {
		width: 80px;
	}
	td {
		height: 32px;
		padding: 0;
		border-bottom: 1px solid var(--line);
		color: var(--text-2);
	}
	.status {
		display: flex;
		align-items: center;
		gap: 6px;
		color: var(--text);
	}
	.yes {
		color: var(--accent);
		font-weight: 500;
	}
	.no {
		color: var(--text-3);
	}
	h4 {
		margin: var(--space-5) 0 0;
		font: 500 12px/16px var(--font-ui);
		color: var(--text-3);
	}
	ul {
		list-style: none;
		margin: var(--space-2) 0 0;
		padding: 0;
		border-top: 1px solid var(--line);
	}
	li {
		display: grid;
		grid-template-columns: minmax(0, 1fr) 16px minmax(0, 1fr);
		column-gap: var(--space-3);
		align-items: center;
		padding: var(--space-1) 0;
		line-height: 20px;
		border-bottom: 1px solid var(--line);
	}
	li :global(.icon) {
		color: var(--text-3);
	}
	.any {
		color: var(--text-3);
	}
	.none {
		margin: var(--space-2) 0 0;
		color: var(--text-3);
	}
</style>
