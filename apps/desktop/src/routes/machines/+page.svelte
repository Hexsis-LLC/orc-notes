<!--
	Other machines (sync-service FR-018): every other machine's work as this
	machine's read-only copy of it holds it, labelled with its machine: its
	workspaces with their sessions and entries, and its own global and harness
	instructions. Nothing here can be changed: agents change a machine's work
	only on that machine (ADR 0007). It follows the sync worker, so work
	another machine sends shows as it arrives.
-->
<script lang="ts">
	import { workspaceKey } from '$lib/nav/machine';
	import { resolve } from '$lib/nav/route';
	import { onMount } from 'svelte';
	import { api, live, onSyncChanged, type Instruction } from '$lib/api';
	import StatusGlyph from '$lib/components/StatusGlyph.svelte';
	import StoppedCopy from '$lib/components/sync/StoppedCopy.svelte';
	import { glyphFor, groupLabels } from '$lib/components/entries/state';
	import { cadenceLabel } from '$lib/format/cadence';
	import { harnessName } from '$lib/format/harness';
	import { setCrumbs } from '$lib/nav/current.svelte';

	const result = live(() => api.otherMachines());

	onMount(() => {
		const pending = onSyncChanged(() => void result.refetch()).catch(() => null);
		// Stopping fails only when the IPC behind it is already gone.
		return () => void pending.then((unlisten) => unlisten?.()).catch(() => {});
	});

	setCrumbs(() => [{ label: 'Other machines' }]);

	function instructionsOf(groups: {
		global: Instruction[];
		harness: { harness: string; instructions: Instruction[] }[];
	}): { label: string; instructions: Instruction[] }[] {
		return [
			{ label: 'Global', instructions: groups.global },
			...groups.harness.map((group) => ({
				label: harnessName(group.harness),
				instructions: group.instructions
			}))
		].filter((group) => group.instructions.length > 0);
	}
</script>

<header class="page">
	<h1>Other machines</h1>
	<p class="sub">
		Their work as they last sent it, read-only: agents change it only on its own machine.
	</p>
</header>

<div class="machines">
	{#if result.error && !result.value}
		<p class="none">Couldn't read the other machines: {result.error.message}</p>
	{:else if result.value && result.value.machines.length === 0}
		<p class="none">
			No other machine's work here yet. Once this machine is connected to your sync service, the
			work your other machines send shows here.
		</p>
	{:else if result.value}
		{#each result.value.machines as machine (machine.id)}
			<section class="machine" aria-labelledby={`machine-${machine.id}`}>
				<h2 id={`machine-${machine.id}`}>
					<span>{machine.name}</span>
					{#if machine.slot !== null}<span class="meta">slot {machine.slot}</span>{/if}
					<span class="meta">read-only copy</span>
				</h2>
				{#if machine.stopped}
					<div class="stopped">
						<StoppedCopy
							name={machine.name}
							seq={machine.stopped.seq}
							why={machine.stopped.why}
							cause={machine.stopped.cause}
							live
						/>
						<p class="then">It shows {machine.name}'s work as it was then.</p>
					</div>
				{/if}
				{#if machine.workspaces.length === 0 && instructionsOf(machine.instructions).length === 0 && machine.friction_policies.length === 0}
					<p class="none">Nothing from {machine.name} yet.</p>
				{/if}
				{#each machine.workspaces as held (held.workspace.name)}
					<section
						class="workspace"
						aria-labelledby={`workspace-${machine.id}-${held.workspace.name}`}
					>
						<h3 id={`workspace-${machine.id}-${held.workspace.name}`}>
							<a
								href={resolve('/w/[workspace]', {
									workspace: workspaceKey(held.workspace.name, machine.id)
								})}
							>
								{held.workspace.name}
							</a>
						</h3>
						{#if held.sessions.length === 0}
							<p class="none">No sessions.</p>
						{:else}
							<ul
								class="sessions"
								aria-label={`Sessions in ${held.workspace.name} on ${machine.name}`}
							>
								{#each held.sessions as session (session.name)}
									<li>
										<span class="name">{session.name}</span>
										<span class="meta">{harnessName(session.harness)}</span>
										{#if session.state === 'closed'}<span class="meta">closed</span>{/if}
										<span class="meta">{session.unfinished_count} unfinished</span>
									</li>
								{/each}
							</ul>
						{/if}
						{#if held.entries.length === 0}
							<p class="none">No unfinished entries.</p>
						{:else}
							<ul
								class="entries"
								aria-label={`Entries in ${held.workspace.name} on ${machine.name}`}
							>
								{#each held.entries as entry (entry.id)}
									<li>
										<StatusGlyph state={glyphFor(entry)} />
										<span class="id">{entry.id}</span>
										<span class="title">{entry.title}</span>
										<span class="meta">{entry.status} · {groupLabels[entry.status_group]}</span>
										<span class="meta">{entry.session}</span>
									</li>
								{/each}
							</ul>
						{/if}
					</section>
				{/each}
				{#each instructionsOf(machine.instructions) as group (group.label)}
					<section class="workspace" aria-label={`${group.label} instructions on ${machine.name}`}>
						<h3>
							{group.label} instructions <span class="meta">apply only on {machine.name}</span>
						</h3>
						<ul class="entries">
							{#each group.instructions as instruction (instruction.id)}
								<li>
									<span class="id">{instruction.id}</span>
									<span class="title">{instruction.text}</span>
									<span class="meta">{cadenceLabel(instruction.cadence)}</span>
								</li>
							{/each}
						</ul>
					</section>
				{/each}
				{#if machine.friction_policies.length > 0}
					<section class="workspace" aria-label={`Friction policies on ${machine.name}`}>
						<h3>Friction policies <span class="meta">apply only on {machine.name}</span></h3>
						<ul class="entries">
							{#each machine.friction_policies as policy (policy.kind)}
								<li>
									<span class="title">{policy.kind === 'all' ? 'Every kind' : policy.kind}</span>
									<span class="meta">{policy.mode}</span>
								</li>
							{/each}
						</ul>
					</section>
				{/if}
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
	.machines {
		padding: var(--space-4) var(--gutter) var(--space-6);
		overflow-y: auto;
	}
	.machine + .machine {
		margin-top: var(--space-6);
	}
	h2,
	h3 {
		display: flex;
		flex-wrap: wrap;
		align-items: baseline;
		gap: var(--space-2);
		margin: 0 0 var(--space-2);
	}
	h2 {
		font: var(--type-card);
	}
	h3 {
		font: var(--type-lead);
	}
	.workspace {
		margin-top: var(--space-4);
	}
	ul {
		list-style: none;
		margin: 0 0 var(--space-3);
		padding: 0;
	}
	li {
		display: flex;
		flex-wrap: wrap;
		align-items: baseline;
		gap: var(--space-2);
		padding: var(--space-1) 0;
		border-bottom: 1px solid var(--line);
	}
	.id {
		min-width: 4ch;
		color: var(--text-3);
		font: var(--type-id);
	}
	.title,
	.name {
		color: var(--text);
	}
	.meta {
		color: var(--text-3);
		font: var(--type-meta);
	}
	.none,
	.stopped {
		margin: 0 0 var(--space-3);
		color: var(--text-3);
	}
	.stopped {
		min-width: 0;
	}
	.then {
		margin: var(--space-1) 0 0;
	}
</style>
