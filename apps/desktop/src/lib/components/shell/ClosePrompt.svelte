<!--
	The close prompt (close-to-menu-bar FR-004): when the window is closed
	with the close behaviour set to ask, the backend keeps it open and asks
	here whether to keep Orc Notes running in the menu bar (the tray on
	Linux) or quit. Don't ask again makes the answer the close behaviour,
	which Settings › General changes back. Cancel, Escape, or a click outside
	leaves the window open and calls nothing. It's mounted in the root
	layout, so it shows over every view.
-->
<script lang="ts">
	import { onMount } from 'svelte';
	import type { Attachment } from 'svelte/attachments';
	import { api, ApiError, onCloseRequested, type CloseChoice } from '$lib/api';
	import ActionButton from '$lib/components/settings/ActionButton.svelte';
	import { currentPlatform } from '$lib/platform';

	let open = $state(false);
	let remember = $state(false);
	let answering = $state(false);
	/** Why the last answer failed, shown in the prompt, which sits over any toast. */
	let failed = $state<string | null>(null);
	let dialog: HTMLDialogElement | undefined;

	const place = currentPlatform() === 'linux' ? 'the tray' : 'the menu bar';

	/** Keep running, the default answer, which has focus when the prompt opens. */
	function focusDefault() {
		dialog?.querySelector<HTMLButtonElement>('.buttons button:last-child')?.focus();
	}

	onMount(() => {
		const stop = onCloseRequested(() => {
			// Closing again while the prompt shows keeps the one prompt.
			if (open) {
				focusDefault();
				return;
			}
			remember = false;
			failed = null;
			open = true;
		}).catch(() => null);
		// Stopping fails only when the IPC behind it is already gone.
		return () => void stop.then((unlisten) => unlisten?.()).catch(() => {});
	});

	const show: Attachment<HTMLDialogElement> = (node) => {
		dialog = node;
		node.showModal();
		focusDefault();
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

	// Escape closes the prompt only: it never also goes back from an entry
	// or closes the drawer behind it.
	function onkeydown(event: KeyboardEvent) {
		if (event.key === 'Escape') event.stopPropagation();
	}

	async function answer(choice: CloseChoice) {
		answering = true;
		failed = null;
		try {
			await api.answerClose(choice, remember);
			close();
		} catch (reason) {
			const action = choice === 'quit' ? 'quit Orc Notes' : 'close the window';
			failed = `Couldn't ${action}: ${ApiError.from(reason).message}`;
		} finally {
			answering = false;
		}
	}
</script>

{#if open}
	<dialog
		aria-labelledby="close-prompt-title"
		aria-describedby="close-prompt-body"
		onclose={() => (open = false)}
		onclick={outside}
		{onkeydown}
		{@attach show}
	>
		<!-- The padding is the content's own, so a click in it lands here and only the backdrop closes the prompt. -->
		<div class="content">
			<h2 id="close-prompt-title">Keep Orc Notes running?</h2>
			<p id="close-prompt-body">
				Orc Notes can keep running in {place}, where its icon opens this window again, or quit.
			</p>
			<label class="remember">
				<input type="checkbox" aria-describedby="close-prompt-hint" bind:checked={remember} />
				<span>Don't ask again</span>
			</label>
			<p id="close-prompt-hint" class="hint">Change this in Settings › General.</p>
			{#if failed}<p class="error" role="alert">{failed}</p>{/if}
			<div class="buttons">
				<ActionButton onclick={close}>Cancel</ActionButton>
				<ActionButton disabled={answering} onclick={() => void answer('quit')}>Quit</ActionButton>
				<ActionButton primary disabled={answering} onclick={() => void answer('keep_running')}>
					Keep running
				</ActionButton>
			</div>
		</div>
	</dialog>
{/if}

<style>
	dialog {
		width: min(420px, calc(100vw - 2 * var(--space-4)));
		max-height: calc(100vh - 2 * var(--space-4));
		overflow: auto;
		padding: 0;
		border: 1px solid var(--line-2);
		border-radius: var(--radius-card);
		background: var(--bg);
		color: var(--text);
	}
	dialog::backdrop {
		background: rgb(0 0 0 / 0.3);
	}
	.content {
		padding: var(--space-5);
	}
	h2 {
		margin: 0;
		font: 600 15px/24px var(--font-ui);
	}
	p {
		margin: var(--space-2) 0 0;
		color: var(--text-2);
		text-wrap: pretty;
	}
	/* The checkbox sits on its label's first line, its box on the text's
	   centre line. */
	.remember {
		display: flex;
		align-items: center;
		gap: var(--space-2);
		width: fit-content;
		margin-top: var(--space-4);
		cursor: pointer;
	}
	.remember input {
		flex: none;
		width: 14px;
		height: 14px;
		margin: 0;
		accent-color: var(--text);
		cursor: pointer;
	}
	.remember input:focus-visible {
		outline: 2px solid var(--accent);
		outline-offset: 2px;
	}
	/* Under the label's text, past the checkbox, so both start on one edge. */
	.hint {
		margin: var(--space-1) 0 0 calc(14px + var(--space-2));
		font: var(--type-meta);
		color: var(--text-3);
	}
	.error {
		margin-top: var(--space-4);
		color: var(--text);
	}
	.buttons {
		display: flex;
		flex-wrap: wrap;
		justify-content: flex-end;
		gap: var(--space-2);
		margin-top: var(--space-5);
	}
</style>
