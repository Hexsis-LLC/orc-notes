<!--
	One workspace in Settings › Workspaces (workspace-delete FR-018): its
	name, its location as the Workspaces page shows it, its sessions and
	entries, "Shared" when it's shared, and Delete…. Another machine's
	workspace names its machine, counted from its copy, and its Delete…,
	named with that machine, is disabled with FR-013's reason; one the delete
	would refuse here says why, in the CLI's words, before anyone types its
	name. A shared workspace's one row says to unlink it first (sync-service
	FR-064). One already deleted is going, and shows nothing.
-->
<script lang="ts">
	import {
		api,
		ApiError,
		live,
		type DeletePreview,
		type Location,
		type WorkspaceCard
	} from '$lib/api';
	import ActionButton from '$lib/components/settings/ActionButton.svelte';
	import { keyFor } from '$lib/nav/machine';
	import SettingsRow from '$lib/components/settings/SettingsRow.svelte';
	import { locationKind, NO_LOCATION, NO_LOCATION_WHY } from '$lib/format/location';

	let {
		card,
		ondelete
	}: {
		card: WorkspaceCard;
		/**
		 * Opens the confirmation for this workspace's preview, with where it
		 * lives here and the Delete… that opened it, which gets focus back.
		 */
		ondelete: (preview: DeletePreview, location: Location | null, opener: HTMLElement) => void;
	} = $props();

	// Another machine's workspace is counted from its read-only copy, by its
	// key. One refused as deleted is going: the delete that took it says so,
	// and its row shows no refusal meant for agents (review of #184, L2).
	const preview = live(() =>
		api.workspaceDeletePreview(keyFor(card)).catch((reason: unknown) => {
			if (ApiError.from(reason).code === 'WORKSPACE_DELETED') return null;
			throw reason;
		})
	);
	let elsewhere = $derived(
		card.read_only && !card.parts ? (card.machine?.name ?? 'another machine') : null
	);
	let refusal = $derived(
		elsewhere === null && preview.error ? ApiError.from(preview.error).message : null
	);
	let noteId = $derived(`workspace-${card.machine?.id ?? 'here'}-${card.name}-why`);
	const plural = (n: number, one: string, many: string) => `${n} ${n === 1 ? one : many}`;
</script>

{#snippet why()}
	{#if elsewhere}
		<span id={noteId}>
			Belongs to {elsewhere}. Delete it there, and it goes from every machine.
		</span>
	{:else}
		<span id={noteId}>{refusal}</span>
	{/if}
{/snippet}

<SettingsRow label={card.name} note={elsewhere !== null || refusal !== null ? why : undefined}>
	{#snippet value()}
		{#if elsewhere}
			<span class="where">On {elsewhere}</span>
		{:else if card.location}
			<span class="path" title={card.location.path}>
				<span class="visually-hidden">{locationKind(card.location)}</span>
				{card.location.path}
			</span>
		{:else}
			<span class="where" title={NO_LOCATION_WHY}>{NO_LOCATION}</span>
		{/if}
		{#if preview.value}
			<span class="counts">
				{plural(preview.value.sessions, 'session', 'sessions')} · {plural(
					preview.value.entries,
					'entry',
					'entries'
				)}{#if preview.value.shared}&nbsp;· <span class="tag">Shared</span>{/if}
			</span>
		{/if}
	{/snippet}
	{#snippet control()}
		<ActionButton
			disabled={elsewhere !== null || refusal !== null || !preview.value}
			describedby={elsewhere !== null || refusal !== null ? noteId : undefined}
			label={elsewhere ? `Delete ${card.name} on ${elsewhere}…` : `Delete ${card.name}…`}
			onclick={(event) =>
				preview.value && ondelete(preview.value, card.location, event.currentTarget)}
		>
			Delete…
		</ActionButton>
	{/snippet}
</SettingsRow>

<style>
	.path {
		display: block;
		font: var(--type-id);
		color: var(--text-3);
		overflow-wrap: anywhere;
	}
	.where {
		display: block;
		color: var(--text-3);
	}
	.counts {
		display: block;
		color: var(--text-2);
	}
	.tag {
		color: var(--text);
		font-weight: 500;
	}
</style>
