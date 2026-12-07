<script lang="ts">
	import { page } from '$app/state';
	import { api, live } from '$lib/api';
	import Icon from '$lib/components/Icon.svelte';
	import InstructionRows from '$lib/components/instructions/InstructionRows.svelte';
	import ReadOnlyNote from '$lib/components/instructions/ReadOnlyNote.svelte';
	import '$lib/components/instructions/instructions.css';
	import { harnessName } from '$lib/format/harness';
	import { setCrumbs } from '$lib/nav/current.svelte';

	// This machine's instructions and, on a connected machine, every other
	// machine's it keeps, each saying which machines it applies on and
	// whose it is (sync-service FR-036).
	const result = live(() => api.machineInstructions());
	let here = $derived(result.value?.this_machine ?? null);
	let focus = $derived(page.url.searchParams.get('focus'));

	setCrumbs(() => [{ label: 'Instructions' }]);
</script>

<header class="page">
	<h1>Instructions</h1>
	<p class="sub">
		{#if here}
			Global, per machine, and per harness, for every workspace; each says which machines it applies
			on
		{:else}
			Global and per harness, for every workspace on this Mac
		{/if}
	</p>
	<ReadOnlyNote />
</header>

<div class="instructions">
	<div class="head" aria-hidden="true">
		<span>ID</span><span>Instruction</span><span>Cadence</span><span></span>
	</div>
	{#if result.error && !result.value}
		<p class="none">Couldn't read the instructions: {result.error.message}</p>
	{:else if result.value}
		<section aria-labelledby="global">
			<h2 class="group" id="global">
				<Icon name="globe" /><span>Global</span><span class="n">{result.value.global.length}</span>
				<span class="sub">
					{here ? 'Every session, in every harness' : 'Every session on this Mac'}
				</span>
			</h2>
			{#if result.value.global.length === 0}
				<p class="none">No global instructions.</p>
			{:else}
				<InstructionRows instructions={result.value.global} {here} {focus} />
			{/if}
		</section>
		{#each result.value.harness as group (group.harness)}
			<section aria-labelledby={`harness-${group.harness}`}>
				<h2 class="group" id={`harness-${group.harness}`}>
					<Icon name="session" /><span>{harnessName(group.harness)}</span>
					<span class="n">{group.instructions.length}</span>
					<span class="sub">Every session in {harnessName(group.harness)}</span>
				</h2>
				<InstructionRows instructions={group.instructions} {here} {focus} />
			</section>
		{/each}
	{/if}
</div>

<style>
	.page {
		flex: none;
		display: flex;
		flex-wrap: wrap;
		align-items: baseline;
		column-gap: var(--space-3);
		row-gap: var(--space-1);
		padding: var(--space-5) var(--gutter) var(--space-4);
		border-bottom: 1px solid var(--line);
	}
	h1 {
		margin: 0;
		font: var(--type-title);
		letter-spacing: -0.01em;
	}
	.page .sub {
		margin: 0;
		color: var(--text-3);
	}
</style>
