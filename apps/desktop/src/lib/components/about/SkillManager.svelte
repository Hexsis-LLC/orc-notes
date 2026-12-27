<!--
	Skill management (FR-022): install the skill when it's absent, update it
	when its copy differs from the app's, and remove it after a confirmation.
	A file Orc Notes didn't write is left alone, so it offers no action.
	The core's rules apply, so a refusal (such as a skill folder that's a
	symbolic link) shows as the core says it, through `onmessage`.
-->
<script lang="ts">
	import { api, ApiError, type SkillStatus } from '$lib/api';
	import { harnessName } from '$lib/format/harness.svelte';
	import { toasts } from '$lib/nav/toasts.svelte';
	import ActionButton from '../settings/ActionButton.svelte';

	let {
		skill,
		appVersion,
		onchange,
		onmessage
	}: {
		skill: SkillStatus;
		appVersion: string;
		onchange: () => void;
		/** What the last action left to say: that agents acknowledge it, or the core's refusal. */
		onmessage: (message: { kind: 'ack' | 'error'; text: string } | null) => void;
	} = $props();

	let busy = $state(false);
	let dialogId = $derived(`remove-${skill.harness}`);
	const dialog = () => document.getElementById(dialogId) as HTMLDialogElement | null;

	let name = $derived(harnessName(skill.harness));
	let outdated = $derived(
		skill.installed && (skill.copy ? skill.copy === 'outdated' : skill.version !== appVersion)
	);

	async function run(action: 'install' | 'update' | 'remove') {
		busy = true;
		onmessage(null);
		try {
			if (action === 'install') await api.skillInstall(skill.harness);
			if (action === 'update') await api.skillUpdate(skill.harness);
			if (action === 'remove') await api.skillRemove(skill.harness);
			if (action !== 'remove') {
				// After an install or update, the CLI holds writes until an agent acknowledges it (ADR 0006).
				onmessage({
					kind: 'ack',
					text: 'Agents reread the skill and run orcnotes skills ack before their next write; the CLI holds writes until then.'
				});
			}
			toasts.show(
				action === 'remove'
					? `Removed the ${name} skill`
					: `${action === 'install' ? 'Installed' : 'Updated'} the ${name} skill to ${appVersion}`
			);
			onchange();
		} catch (reason) {
			const message = ApiError.from(reason).message;
			onmessage({ kind: 'error', text: message });
			toasts.error(`Couldn't ${action} the ${name} skill: ${message}`);
		} finally {
			busy = false;
		}
	}

	function confirmRemove() {
		dialog()?.close();
		void run('remove');
	}
</script>

{#if skill.copy === 'foreign'}
	<!-- No action: only the person may move or remove someone else's file. -->
{:else if !skill.installed}
	<ActionButton primary disabled={busy} onclick={() => run('install')}>Install</ActionButton>
{:else}
	{#if outdated}
		<ActionButton primary disabled={busy} onclick={() => run('update')}>
			Update to {appVersion}
		</ActionButton>
	{/if}
	<ActionButton disabled={busy} onclick={() => dialog()?.showModal()}>Remove…</ActionButton>
{/if}

<dialog id={dialogId} aria-labelledby={`${dialogId}-title`} aria-describedby={`${dialogId}-body`}>
	<h3 id={`${dialogId}-title`}>Remove the {name} skill?</h3>
	<p id={`${dialogId}-body`}>
		This deletes <code>{skill.path}</code>. Until it's installed again, the <code>orcnotes</code> CLI
		refuses agents' writes, because they'd work without its instructions.
	</p>
	<div class="buttons">
		<ActionButton onclick={() => dialog()?.close()}>Keep it</ActionButton>
		<ActionButton danger onclick={confirmRemove}>Remove</ActionButton>
	</div>
</dialog>

<style>
	dialog {
		width: 440px;
		padding: var(--space-5);
		border: 1px solid var(--line-2);
		border-radius: var(--radius-card);
		background: var(--bg);
		color: var(--text);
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
	}
	code {
		font: var(--type-id);
		color: var(--text);
	}
	.buttons {
		display: flex;
		justify-content: flex-end;
		gap: var(--space-2);
		margin-top: var(--space-5);
	}
</style>
