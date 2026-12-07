<script lang="ts">
	import { page } from '$app/state';
	import { api, live } from '$lib/api';
	import Icon from '$lib/components/Icon.svelte';
	import InstructionRows from '$lib/components/instructions/InstructionRows.svelte';
	import ReadOnlyNote from '$lib/components/instructions/ReadOnlyNote.svelte';
	import '$lib/components/instructions/instructions.css';
	import { harnessName } from '$lib/format/harness';
	import { setCrumbs } from '$lib/nav/current.svelte';
	import { workspaceKey } from '$lib/nav/machine';

	const result = live(() => api.machineInstructions());
	// Other machines' global and harness instructions, read-only: they apply
	// only on their own machine (sync-service FR-030, FR-031).
	const others = live(() => api.otherMachines());
	let otherGroups = $derived(
		(others.value?.machines ?? []).flatMap((machine) =>
			[
				{ label: 'Global', icon: 'globe' as const, instructions: machine.instructions.global },
				...machine.instructions.harness.map((group) => ({
					label: harnessName(group.harness),
					icon: 'session' as const,
					instructions: group.instructions
				}))
			]
				.filter((group) => group.instructions.length > 0)
				.map((group) => ({ ...group, machine }))
		)
	);
	let focus = $derived(page.url.searchParams.get('focus'));

	setCrumbs(() => [{ label: 'Instructions' }]);
</script>

<header class="page">
	<h1>Instructions</h1>
	<p class="sub">Global and per harness, for every workspace on this Mac</p>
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
				<span class="sub">Every session on this Mac</span>
			</h2>
			{#if result.value.global.length === 0}
				<p class="none">No global instructions.</p>
			{:else}
				<InstructionRows instructions={result.value.global} {focus} />
			{/if}
		</section>
		{#each result.value.harness as group (group.harness)}
			<section aria-labelledby={`harness-${group.harness}`}>
				<h2 class="group" id={`harness-${group.harness}`}>
					<Icon name="session" /><span>{harnessName(group.harness)}</span>
					<span class="n">{group.instructions.length}</span>
					<span class="sub">Every session in {harnessName(group.harness)}</span>
				</h2>
				<InstructionRows instructions={group.instructions} {focus} />
			</section>
		{/each}
		{#each otherGroups as group (`${group.machine.id}/${group.label}`)}
			<section aria-labelledby={`other-${group.machine.id}-${group.label}`}>
				<h2 class="group" id={`other-${group.machine.id}-${group.label}`}>
					<Icon name={group.icon} /><span>{group.label} on {group.machine.name}</span>
					<span class="n">{group.instructions.length}</span>
					<span class="sub">Read-only; they apply on {group.machine.name}</span>
				</h2>
				<InstructionRows
					instructions={group.instructions}
					workspace={workspaceKey('', group.machine.id)}
					machine={group.machine.id}
					{focus}
				/>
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
