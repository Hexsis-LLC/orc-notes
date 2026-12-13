<!--
	Settings › Workspaces (workspace-delete FR-018, FR-019): one row per
	workspace, this machine's and the other machines', with Delete…, the one
	place the app changes work (ADR 0007). A delete closes the dialog, takes
	the row out as soon as it returns, says "Deleted <name>", adding that it's
	being erased from the other machines while its delete waits to be sent,
	and forgets the workspace's remembered view. When the record of deletions
	or the checkpoint failed, the toast is an error that adds the CLI's
	sentence for each, so the person knows a checkout of it may not be told it
	was deleted (review of #184, M). Focus goes back to Delete… when the
	dialog closes, or to the group's heading when its row went.
-->
<script lang="ts">
	import { SvelteMap } from 'svelte/reactivity';
	import {
		api,
		live,
		type DeletePreview,
		type Location,
		type WorkspaceCard,
		type WorkspaceDeleted
	} from '$lib/api';
	import DeleteWorkspaceDialog from '$lib/components/settings/DeleteWorkspaceDialog.svelte';
	import SettingsGroup from '$lib/components/settings/SettingsGroup.svelte';
	import WorkspaceRow from '$lib/components/settings/WorkspaceRow.svelte';
	import { toasts } from '$lib/nav/toasts.svelte';
	import { forgetWorkspace } from '$lib/prefs/preferences.svelte';

	const cards = live(() => api.workspaces());
	/**
	 * This machine's workspaces deleted here, by name, each with when it was
	 * made, whose rows stay out while the list still holds them. A read that
	 * lands late, or one a newer read replaced, can show the list from before
	 * the delete (review of #184), so the row stays out until no read holds
	 * that workspace; one made again under the name was made later, and shows.
	 */
	const removed = new SvelteMap<string, string>();
	let shown = $derived(
		(cards.value?.workspaces ?? []).filter(
			(card: WorkspaceCard) => card.machine || removed.get(card.name) !== card.created_at
		)
	);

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

	/** The CLI's sentences for what the delete couldn't finish (`orcnotes workspace delete`). */
	function failures({ record_failure, checkpoint_failure }: WorkspaceDeleted['deleted']): string[] {
		const said: string[] = [];
		if (checkpoint_failure !== null) {
			said.push(
				`The checkpoint failed (${checkpoint_failure}), so the deleted data stays in the database's files until a later checkpoint finishes.`
			);
		}
		if (record_failure?.kind === 'unreadable') {
			said.push(
				`The record of deletions at ${record_failure.path} can't be read (${record_failure.reason}), so it was left as it is. This delete isn't in it, and the deletions it holds are no longer reported either: a checkout of any of them is told it has no workspace rather than that you deleted it. Repair the file, or move it aside to start a new record.`
			);
		} else if (record_failure?.kind === 'unwritable') {
			said.push(
				`The record of deletions at ${record_failure.path} couldn't be written (${record_failure.reason}), so a checkout of this workspace will be told it has no workspace rather than that you deleted it.`
			);
		}
		return said;
	}

	function deleted({ deleted, erasing }: WorkspaceDeleted) {
		gone = true;
		const name = deleted.workspace;
		const card = cards.value?.workspaces.find((card) => !card.machine && card.name === name);
		if (card) removed.set(name, card.created_at);
		forgetWorkspace(name);
		const done = erasing
			? `Deleted ${name}. Erasing it from the other machines…`
			: `Deleted ${name}`;
		const failed = failures(deleted);
		if (failed.length > 0) {
			toasts.show(`${erasing ? done : `${done}.`} ${failed.join(' ')}`, { tone: 'error' });
		} else {
			toasts.show(done);
		}
		void cards.refetch();
	}
</script>

<SettingsGroup id="workspaces-title" title="Workspaces">
	{#if cards.value}
		{#each shown as card (`${card.machine?.id ?? 'here'}/${card.name}`)}
			<WorkspaceRow {card} ondelete={open} />
		{:else}
			<!-- A database the CLI created before `orcnotes init` made a workspace. -->
			<p class="sub">No workspaces yet.</p>
		{/each}
	{:else if cards.error?.code === 'DATABASE_MISSING'}
		<!-- A fresh install opens Settings before any workspace exists (issue #214). -->
		<p class="sub">No workspaces yet.</p>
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
