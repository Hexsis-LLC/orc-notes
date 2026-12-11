<!--
	Abandoning unsent deletes in Settings › Sync (workspace-delete FR-014,
	FR-015): the service this machine leaves, and its other machines, keep
	each workspace for good, so the person types each one's name before
	Connect or Disconnect goes ahead. A refused connect that used up its
	connect token asks for a new one here, which the retry sends. It follows
	the approved prototype in docs/design/prototypes/workspace-delete/.
-->
<script lang="ts">
	import ActionButton from '$lib/components/settings/ActionButton.svelte';
	import type { Attachment } from 'svelte/attachments';

	let {
		workspaces,
		service,
		action,
		needsToken,
		onconfirm,
		onclose
	}: {
		workspaces: string[];
		/** The service that keeps them, or null when the refusal doesn't name it. */
		service: string | null;
		/** What going ahead does: connect, or disconnect. */
		action: 'connect' | 'disconnect';
		/** Whether the refused connect used up its token, so going ahead needs a new one. */
		needsToken: boolean;
		/** Goes ahead, with the new connect token when one was asked for. */
		onconfirm: (token: string | null) => void;
		/** Called once the dialog has closed, whether it went ahead or not. */
		onclose: () => void;
	} = $props();

	let typed = $state<string[]>([]);
	let token = $state('');
	let dialog: HTMLDialogElement | undefined;
	let matched = $derived(
		workspaces.every((name, at) => typed[at] === name) && (!needsToken || token.trim() !== '')
	);
	let many = $derived(workspaces.length > 1);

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

	function outside(event: MouseEvent) {
		if (event.target === dialog) close();
	}

	function confirm() {
		if (!matched) return;
		// Going ahead first, so the caller knows not to put focus back on Keep.
		onconfirm(needsToken ? token.trim() : null);
		close();
	}
</script>

<dialog
	aria-labelledby="abandon-title"
	aria-describedby="abandon-body"
	{onclose}
	onclick={outside}
	{@attach open}
>
	<!-- The padding is the content's own, so a click in it lands here and only the backdrop closes the dialog. -->
	<div class="content">
		<h3 id="abandon-title">Abandon the {many ? 'deletes' : 'delete'}?</h3>
		<p id="abandon-body">
			{#if service}<code>{service}</code>{:else}The service this machine was on{/if} and its other machines
			will keep
			{#each workspaces as name, at (at)}{#if at > 0}{at === workspaces.length - 1
						? ' and '
						: ', '}{/if}<code>{name}</code>{/each}
			for good. Nothing in Orc Notes can erase {many ? 'them' : 'it'} there later.
		</p>
		{#each workspaces as name, at (at)}
			<label class="confirm">
				<span>Type <code>{name}</code> to confirm</span>
				<input type="text" autocomplete="off" spellcheck="false" bind:value={typed[at]} />
			</label>
		{/each}
		{#if needsToken}
			<label class="confirm">
				<span>New connect token, as its web UI shows it</span>
				<input
					type="password"
					autocomplete="off"
					spellcheck="false"
					placeholder="ocs_connect_…"
					bind:value={token}
				/>
			</label>
			<p class="hint">The connect that was refused used up its token.</p>
		{/if}
		<div class="buttons">
			<ActionButton onclick={close}>Keep the {many ? 'deletes' : 'delete'}</ActionButton>
			<ActionButton danger disabled={!matched} onclick={confirm}>
				Abandon and {action}
			</ActionButton>
		</div>
	</div>
</dialog>

<style>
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
	}
	dialog p {
		margin: var(--space-2) 0 0;
		color: var(--text-2);
		text-wrap: pretty;
		overflow-wrap: anywhere;
	}
	code {
		font: var(--type-id);
		color: var(--text);
	}
	.hint {
		margin: var(--space-1) 0 0;
		font: var(--type-meta);
		color: var(--text-3);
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
	.buttons {
		display: flex;
		flex-wrap: wrap;
		justify-content: flex-end;
		gap: var(--space-2);
		margin-top: var(--space-5);
	}
</style>
