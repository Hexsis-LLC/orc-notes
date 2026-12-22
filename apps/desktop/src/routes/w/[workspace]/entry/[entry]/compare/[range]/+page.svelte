<script lang="ts">
	import { goto } from '$app/navigation';
	import { resolve } from '$lib/nav/route';
	import { page } from '$app/state';
	import { api, live } from '$lib/api';
	import { fieldName, fieldValue } from '$lib/components/entry/diff';
	import { notFinal } from '$lib/components/entry/final';
	import { getWorkspace } from '$lib/components/workspace/context';
	import DiffView from '$lib/components/entry/DiffView.svelte';
	import '$lib/components/entry/entry-page.css';
	import { workspaceCrumb } from '$lib/nav/lineage';
	import { setCrumbs, setCurrentTarget } from '$lib/nav/current.svelte';

	const context = getWorkspace();
	let workspace = $derived(page.params.workspace ?? '');
	let entry = $derived(page.params.entry ?? '');
	let range = $derived.by(() => {
		const [from, to] = (page.params.range ?? '').split('..').map(Number);
		return { from, to };
	});

	// Two versions compared: changed fields, the body's line diff, and the human note's (FR-014).
	const data = live(
		async () => {
			const ws = page.params.workspace ?? '';
			const id = page.params.entry ?? '';
			const [from, to] = (page.params.range ?? '').split('..').map(Number);
			const [diff, history] = await Promise.all([
				api.compare(ws, id, from, to),
				api.history(ws, id)
			]);
			return { diff: diff.diff, versions: history.versions };
		},
		{ key: () => `${page.params.workspace}/${page.params.entry}/${page.params.range}` }
	);

	setCurrentTarget(() =>
		Number.isInteger(range.from) && Number.isInteger(range.to)
			? { kind: 'compare', workspace, entry, from: range.from, to: range.to }
			: null
	);
	setCrumbs(() => [
		workspaceCrumb(workspace),
		{ id: entry, label: '', href: resolve('/w/[workspace]/entry/[entry]', { workspace, entry }) },
		{ label: `v${range.from} to v${range.to}` }
	]);

	function choose(from: number, to: number) {
		void goto(
			resolve('/w/[workspace]/entry/[entry]/compare/[range]', {
				workspace,
				entry,
				range: `${from}..${to}`
			}),
			{ replaceState: true, keepFocus: true }
		);
	}
</script>

{#snippet versions()}
	{#each data.value?.versions ?? [] as v (v.version)}
		<option value={String(v.version)}>
			v{v.version}{notFinal(context?.value, v) ? ' (not final)' : ''}
		</option>
	{/each}
{/snippet}

{#if data.error && !data.value}
	<p class="entry-page">Couldn't compare {entry}: {data.error.message}</p>
{:else if data.value}
	{@const diff = data.value.diff}
	<div class="entry-page">
		<header class="page-head">
			<h1><span class="id">{entry}</span>Compare versions</h1>
			<div class="facts">
				<label class="pick">
					From <select
						value={String(range.from)}
						onchange={(e) => choose(Number(e.currentTarget.value), range.to)}
					>
						{@render versions()}
					</select>
				</label>
				<label class="pick">
					to <select
						value={String(range.to)}
						onchange={(e) => choose(range.from, Number(e.currentTarget.value))}
					>
						{@render versions()}
					</select>
				</label>
			</div>
		</header>

		<section aria-labelledby="fields-title">
			<h2 id="fields-title">Changed fields</h2>
			{#if diff.fields.length === 0}
				<p class="none">No field changed.</p>
			{:else}
				<table>
					<thead>
						<tr>
							<th scope="col">Field</th><th scope="col">v{diff.from}</th><th scope="col">
								v{diff.to}
							</th>
						</tr>
					</thead>
					<tbody>
						{#each diff.fields as change (change.field)}
							<tr>
								<td>{fieldName(change.field)}</td>
								<td class="before">{fieldValue(change.before, change.field)}</td>
								<td>{fieldValue(change.after, change.field)}</td>
							</tr>
						{/each}
					</tbody>
				</table>
			{/if}
		</section>

		<section aria-labelledby="note-diff-title">
			<h2 id="note-diff-title">Human note</h2>
			<DiffView unified={diff.human_note_diff} label="Human note changes" />
		</section>

		<section aria-labelledby="body-diff-title">
			<h2 id="body-diff-title">Agent notes</h2>
			<DiffView unified={diff.body_diff} label="Agent notes changes" />
		</section>
	</div>
{/if}

<style>
	.pick {
		display: inline-flex;
		align-items: center;
		gap: var(--space-2);
	}
	select {
		height: var(--control);
		padding: 0 var(--space-2);
		border: 1px solid var(--line);
		border-radius: var(--radius-control);
		background: var(--bg);
		color: var(--text);
		font: inherit;
	}
	table {
		width: 100%;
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
	td {
		height: 32px;
		padding: 0 var(--space-3) 0 0;
		border-bottom: 1px solid var(--line);
	}
	.before {
		color: var(--text-3);
	}
	.none {
		margin: 0;
		color: var(--text-3);
	}
</style>
