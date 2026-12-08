<!--
	One workspace in Settings › Workspaces (workspace-delete FR-018): its
	name, its repository path in the mono face or "No repository", its
	sessions and entries, "Shared" when it's shared, and Delete…. Another
	machine's workspace names its machine, and its Delete… is disabled with
	FR-013's reason; one the delete would refuse here says why, in the CLI's
	words, before anyone types its name.
-->
<script lang="ts">
	import { api, ApiError, live, type DeletePreview, type WorkspaceCard } from '$lib/api';
	import ActionButton from '$lib/components/settings/ActionButton.svelte';
	import SettingsRow from '$lib/components/settings/SettingsRow.svelte';

	let {
		card,
		ondelete
	}: {
		card: WorkspaceCard;
		/** Opens the confirmation for this workspace's preview. */
		ondelete: (preview: DeletePreview) => void;
	} = $props();

	// Another machine's workspace is read from its copy; this machine's
	// database doesn't hold it, so nothing is previewed.
	const preview = live(() =>
		card.read_only ? Promise.resolve(null) : api.workspaceDeletePreview(card.name)
	);
	let elsewhere = $derived(card.read_only ? (card.machine?.name ?? 'another machine') : null);
	let refusal = $derived(preview.error ? ApiError.from(preview.error).message : null);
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
		{:else if card.repo_root}
			<span class="path">{card.repo_root}</span>
		{:else}
			<span class="where">No repository</span>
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
			onclick={() => preview.value && ondelete(preview.value)}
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
