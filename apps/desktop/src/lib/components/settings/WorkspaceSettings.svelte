<!--
	Settings › Workspaces (workspace-delete FR-018, FR-019): one row per
	workspace, this machine's and the other machines', with Delete…, the one
	place the app changes work (ADR 0007). A delete closes the dialog, takes
	the row out, says "Deleted <name>", adding that it's being erased from the
	other machines while its delete waits to be sent, and forgets the
	workspace's remembered view. Focus goes back to Delete… when the dialog
	closes, or to the group's heading when its row went.
-->
<script lang="ts">
	import { api, live, type DeletePreview, type Location, type WorkspaceDeleted } from '$lib/api';
	import DeleteWorkspaceDialog from '$lib/components/settings/DeleteWorkspaceDialog.svelte';
	import SettingsGroup from '$lib/components/settings/SettingsGroup.svelte';
	import WorkspaceRow from '$lib/components/settings/WorkspaceRow.svelte';
	import { toasts } from '$lib/nav/toasts.svelte';
	import { forgetWorkspace } from '$lib/prefs/preferences.svelte';

	const cards = live(() => api.workspaces());
	let target = $state<{ preview: DeletePreview; location: Location | null } | null>(null);
	/** The Delete… that opened the dialog, which gets focus back. */
	let opener: HTMLElement | null = null;
	/** Whether the dialog deleted its workspace, whose row and Delete… go. */
	let gone = false;

	function open(preview: DeletePreview, location: Location | null, from: HTMLElement) {
		opener = from;
		gone = false;
		target = { preview, location };
	}

	// Back to the Delete… that opened the dialog, or, once its row went, to
	// the group's heading, never the page's body.
	function closed() {
		target = null;
		const back =
			!gone && opener?.isConnected ? opener : document.getElementById('workspaces-title');
		opener = null;
		back?.focus();
	}

	function deleted({ deleted, erasing }: WorkspaceDeleted) {
		gone = true;
		forgetWorkspace(deleted.workspace);
		toasts.show(
			erasing
				? `Deleted ${deleted.workspace}. Erasing it from the other machines…`
				: `Deleted ${deleted.workspace}`
		);
		void cards.refetch();
	}
</script>

<SettingsGroup id="workspaces-title" title="Workspaces">
	{#if cards.value}
		{#each cards.value.workspaces as card (`${card.machine?.id ?? 'here'}/${card.name}`)}
			<WorkspaceRow {card} ondelete={open} />
		{/each}
	{:else if cards.error}
		<p class="sub">Couldn't read the workspaces: {cards.error.message}</p>
	{/if}
	{#snippet footer()}
		Only you can delete a workspace, here or with <code>orcnotes workspace delete</code> in a terminal.
		Agents can't.
	{/snippet}
</SettingsGroup>

{#if target}
	<DeleteWorkspaceDialog
		preview={target.preview}
		location={target.location}
		onclose={closed}
		ondeleted={deleted}
	/>
{/if}

<style>
	.sub {
		margin: 0;
		padding: var(--space-2) var(--space-4);
		color: var(--text-2);
	}
	code {
		font: var(--type-id);
	}
</style>
