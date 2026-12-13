<script lang="ts">
	import { page } from '$app/state';
	import { api, live, type Instruction } from '$lib/api';
	import Icon from '$lib/components/Icon.svelte';
	import InstructionRows from '$lib/components/instructions/InstructionRows.svelte';
	import ReadOnlyNote from '$lib/components/instructions/ReadOnlyNote.svelte';
	import '$lib/components/instructions/instructions.css';
	import { harnessName } from '$lib/format/harness.svelte';
	import { setCrumbs } from '$lib/nav/current.svelte';

	// This machine's instructions and, on a connected machine, every other
	// machine's it keeps, each saying which machines it applies on and
	// whose it is (sync-service FR-036). Another machine's that doesn't apply
	// here, because the sync service no longer lists its machine or its update
	// is held back, is listed apart, under Not applied here, as
	// `orcnotes instructions` lists it.
	const result = live(() => api.machineInstructions());
	let here = $derived(result.value?.this_machine ?? null);
	let global = $derived(applying(result.value?.global ?? []));
	let harness = $derived(
		(result.value?.harness ?? [])
			.map((group) => ({ harness: group.harness, instructions: applying(group.instructions) }))
			.filter((group) => group.instructions.length > 0)
	);
	let notApplied = $derived(
		[
			...(result.value?.global ?? []),
			...(result.value?.harness ?? []).flatMap((group) => group.instructions)
		].filter((instruction) => instruction.not_applied)
	);

	function applying(instructions: Instruction[]): Instruction[] {
		return instructions.filter((instruction) => !instruction.not_applied);
	}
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
				<Icon name="globe" /><span>Global</span><span class="n">{global.length}</span>
				<span class="sub">
					{here ? 'Every session, in every harness' : 'Every session on this Mac'}
				</span>
			</h2>
			{#if global.length === 0}
				<p class="none">No global instructions.</p>
			{:else}
				<InstructionRows instructions={global} {here} {focus} />
			{/if}
		</section>
		{#each harness as group (group.harness)}
			<section aria-labelledby={`harness-${group.harness}`}>
				<h2 class="group" id={`harness-${group.harness}`}>
					<Icon name="session" /><span>{harnessName(group.harness)}</span>
					<span class="n">{group.instructions.length}</span>
					<span class="sub">Every session in {harnessName(group.harness)}</span>
				</h2>
				<InstructionRows instructions={group.instructions} {here} {focus} />
			</section>
		{/each}
		{#if notApplied.length > 0}
			<section aria-labelledby="not-applied">
				<h2 class="group" id="not-applied">
					<Icon name="alert" /><span>Not applied here</span>
					<span class="n">{notApplied.length}</span>
					<span class="sub">
						From a machine the sync service no longer lists, or held back by a clash with this
						machine's numbers; no session gets them
					</span>
				</h2>
				<InstructionRows instructions={notApplied} {here} {focus} withHarness />
			</section>
		{/if}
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
