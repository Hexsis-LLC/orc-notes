<!--
	The confirmation for deleting a workspace (workspace-delete FR-019): what
	goes, as the CLI shows it, then the workspace's name typed to confirm.
	Delete workspace stays disabled until the field equals the name; Cancel,
	Escape, and a click outside close it with nothing changed. While the
	delete runs, Delete workspace shows it working and none of those close
	the dialog, so a refusal still shows here, in the CLI's words (review of
	#184, L3). It follows the approved prototype in
	docs/design/prototypes/workspace-delete/.
-->
<script lang="ts">
	import {
		api,
		ApiError,
		type DeletePreview,
		type Location,
		type WorkspaceDeleted
	} from '$lib/api';
	import { NO_LOCATION } from '$lib/format/location';
	import ActionButton from '$lib/components/settings/ActionButton.svelte';
	import type { Attachment } from 'svelte/attachments';

	let {
		preview,
		location,
		onclose,
		ondeleted
	}: {
		preview: DeletePreview;
		/** Where it lives here, as the Workspaces page shows it, or null when not recorded. */
		location: Location | null;
		/** Called once the dialog has closed, deleted or not. */
		onclose: () => void;
		ondeleted: (deleted: WorkspaceDeleted) => void;
	} = $props();

	let typed = $state('');
	let busy = $state(false);
	let refusal = $state<string | null>(null);
	let dialog: HTMLDialogElement | undefined;
	let matched = $derived(typed === preview.workspace);

	const plural = (n: number, one: string, many: string) => `${n} ${n === 1 ? one : many}`;
	let rows = $derived([
		location
			? [location.kind === 'repository' ? 'Repository' : 'Folder', location.path, true]
			: ['Folder', NO_LOCATION, false],
		[
			'Sessions',
			`${preview.sessions}${
				preview.open_sessions.length > 0
					? `, ${preview.open_sessions.length === preview.sessions ? '' : `${preview.open_sessions.length} `}open: ${preview.open_sessions.join(', ')}`
					: ''
			}`,
			false
		],
		['Entries', `${preview.entries}, ${preview.unfinished_entries} unfinished`, false],
		[
			'Also',
			`${plural(preview.fog_items, 'fog item', 'fog items')}, ${plural(preview.log_lines, 'log line', 'log lines')}, ${plural(preview.workspace_instructions, 'workspace instruction', 'workspace instructions')}`,
			false
		],
		...(preview.shared
			? [
					[
						'Sync',
						preview.shared.service
							? `Shared with ${preview.shared.service}; erased there${
									preview.shared.machines.length > 0
										? ` and on ${preview.shared.machines.join(', ')}`
										: ''
								}`
							: 'Shared with a service this machine left, which keeps it',
						false
					] as const
				]
			: [])
	] as const);

	// Opens as a modal, with focus in the field, as soon as it's shown.
	const open: Attachment<HTMLDialogElement> = (node) => {
		dialog = node;
		node.showModal();
		node.querySelector('input')?.focus();
		return () => {
			dialog = undefined;
		};
	};

	function close() {
		dialog?.close();
	}

	// Escape asks the dialog to cancel; a delete already running finishes here.
	function cancel(event: Event) {
		if (busy) event.preventDefault();
	}

	// A click on the backdrop lands on the dialog itself, outside its content.
	function outside(event: MouseEvent) {
		if (event.target === dialog && !busy) close();
	}

	async function confirm() {
		if (!matched || busy) return;
		busy = true;
		refusal = null;
		try {
			const deleted = await api.workspaceDelete(preview.workspace, typed);
			ondeleted(deleted);
			close();
		} catch (reason) {
			refusal = ApiError.from(reason).message;
		} finally {
			busy = false;
		}
	}
</script>

<dialog
	aria-labelledby="delete-workspace-title"
	aria-describedby="delete-workspace-body"
	{onclose}
	oncancel={cancel}
	onclick={outside}
	{@attach open}
>
	<!-- The padding is the content's own, so a click in it lands here and only the backdrop closes the dialog. -->
	<div class="content">
		<h3 id="delete-workspace-title">Delete {preview.workspace}?</h3>
		<p id="delete-workspace-body">
			This deletes the workspace and everything in it, here and everywhere it's shared. It can't be
			undone, and Orc Notes makes no backup of it.
		</p>
		<ul class="summary">
			{#each rows as [label, value, mono] (label)}
				<li>
					<span class="k">{label}</span>
					<span class={{ v: true, mono }}>{value}</span>
				</li>
			{/each}
		</ul>
		<label class="confirm">
			<span>Type <code>{preview.workspace}</code> to confirm</span>
			<input type="text" autocomplete="off" spellcheck="false" bind:value={typed} />
		</label>
		{#if refusal}
			<div class="refusal" role="alert">{refusal}</div>
		{/if}
		<div class="buttons">
			<ActionButton disabled={busy} onclick={close}>Cancel</ActionButton>
			<ActionButton danger disabled={!matched} {busy} onclick={() => void confirm()}>
				Delete workspace
			</ActionButton>
		</div>
	</div>
</dialog>

<style>
	/* SkillManager.svelte's dialog, wider for its summary, from 360 px up. */
	dialog {
		width: min(480px, calc(100vw - 2 * var(--space-4)));
		max-height: calc(100vh - 2 * var(--space-4));
		overflow: auto;
		padding: 0;
		border: 1px solid var(--line-2);
		border-radius: var(--radius-card);
		background: var(--bg);
		color: var(--text);
	}
	.content {
		padding: var(--space-5);
	}
	dialog::backdrop {
		background: rgb(0 0 0 / 0.3);
	}
	h3 {
		margin: 0;
		font: 600 15px/24px var(--font-ui);
		overflow-wrap: anywhere;
	}
	dialog p {
		margin: var(--space-2) 0 0;
		color: var(--text-2);
		text-wrap: pretty;
	}
	code {
		font: var(--type-id);
		color: var(--text);
	}
	.summary {
		display: grid;
		grid-template-columns: max-content minmax(0, 1fr);
		margin: var(--space-3) 0 0;
		padding: 0;
		list-style: none;
		border: 1px solid var(--line);
		border-radius: var(--radius-control);
	}
	.summary li {
		display: grid;
		/* Every row shares the list's two columns, so labels and values line up. */
		grid-column: 1 / -1;
		grid-template-columns: subgrid;
		column-gap: var(--space-3);
		padding: 6px var(--space-3);
	}
	.summary li + li {
		border-top: 1px solid var(--line);
	}
	.k {
		color: var(--text-3);
	}
	.v {
		color: var(--text);
		overflow-wrap: anywhere;
	}
	.mono {
		font: var(--type-id);
		line-height: 20px;
	}
	.confirm {
		display: block;
		margin-top: var(--space-4);
	}
	.confirm span {
		display: block;
		margin-bottom: var(--space-1);
	}
	.confirm input {
		box-sizing: border-box;
		width: 100%;
		height: var(--control);
		padding: 0 var(--space-2);
		border: 1px solid var(--line-2);
		border-radius: var(--radius-control);
		background: var(--bg);
		color: var(--text);
		font: var(--type-id);
		line-height: 26px;
	}
	.refusal {
		margin-top: var(--space-3);
		padding: var(--space-2) var(--space-3);
		border: 1px solid var(--line-2);
		border-radius: var(--radius-control);
		background: var(--side);
		color: var(--text);
		text-wrap: pretty;
	}
	.buttons {
		display: flex;
		flex-wrap: wrap;
		justify-content: flex-end;
		gap: var(--space-2);
		margin-top: var(--space-5);
	}
</style>
