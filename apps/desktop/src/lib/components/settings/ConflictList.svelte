<!--
	@component
	The sync conflicts this machine holds, read-only (sync-service FR-042):
	each with its session, what happened, and who settles it, and its refusal
	under Details. A long list starts with its first few, and Show more adds
	the rest and moves focus to the first of them.
-->
<script lang="ts">
	import { tick } from 'svelte';
	import type { SyncConflict } from '$lib/api';
	import OnMachine from '$lib/components/OnMachine.svelte';
	import ReasonDetails from '$lib/components/sync/ReasonDetails.svelte';
	import RelativeTime from '$lib/format/RelativeTime.svelte';
	import { happened, settledBy } from './conflict';

	const FIRST = 5;

	let {
		conflicts,
		machine
	}: {
		conflicts: SyncConflict[];
		/** This machine's name, so only another machine's session names its machine. */
		machine: string | null;
	} = $props();

	let all = $state(false);
	let shown = $derived(all ? conflicts : conflicts.slice(0, FIRST));
	let rest = $derived(conflicts.length - shown.length);

	/** Whether it's another machine's: not here, nor under a name this machine had before it left sync. */
	const elsewhere = (conflict: SyncConflict) =>
		!conflict.here && !conflict.earlier_identity && conflict.machine !== machine;

	let list: HTMLElement | undefined;
	function keepList(element: HTMLElement) {
		list = element;
		return () => (list = undefined);
	}

	async function showAll() {
		all = true;
		await tick();
		list?.querySelectorAll<HTMLElement>(':scope > li')[FIRST]?.focus();
	}
</script>

<ul aria-label="Sync conflicts" {@attach keepList}>
	{#each shown as conflict, i (conflict.id ?? `${conflict.raised_at}/${i}`)}
		<li tabindex="-1">
			<p class="head">
				<span class="name">
					{#if conflict.session}
						{conflict.session}<OnMachine machine={elsewhere(conflict) ? conflict.machine : null} /> in
					{/if}
					{conflict.workspace}
				</span>
				<RelativeTime iso={conflict.raised_at} />
			</p>
			<p>{happened(conflict)} {settledBy(conflict)}</p>
			<ReasonDetails
				why={`${conflict.id ? `${conflict.id}: ` : ''}${conflict.kind} was refused with ${conflict.code}: ${conflict.message}`}
				label={`Why ${conflict.id ?? 'this change'} was refused`}
			/>
		</li>
	{/each}
</ul>
{#if rest > 0}
	<button type="button" onclick={() => void showAll()}>Show {rest} more</button>
{/if}

<style>
	ul {
		margin: 0;
		padding: 0;
		list-style: none;
	}
	li + li {
		margin-top: var(--space-4);
	}
	li:focus-visible {
		outline: 2px solid var(--accent);
		outline-offset: 2px;
	}
	p {
		margin: 0;
		text-wrap: pretty;
		overflow-wrap: anywhere;
	}
	.head {
		display: flex;
		flex-wrap: wrap;
		align-items: baseline;
		gap: 0 var(--space-2);
	}
	.head :global(time) {
		font: var(--type-meta);
		color: var(--text-3);
	}
	.name {
		color: var(--text);
		font-weight: 500;
	}
	button {
		margin-top: var(--space-3);
		padding: 0;
		border: 0;
		background: none;
		color: var(--text-2);
		font: var(--type-meta);
		text-decoration: underline;
		text-underline-offset: 2px;
		cursor: pointer;
	}
	button:hover {
		color: var(--text);
	}
</style>
