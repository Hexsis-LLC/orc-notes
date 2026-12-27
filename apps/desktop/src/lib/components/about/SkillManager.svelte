<!--
	Skill management for one skill folder (FR-022, harness-agent-skills
	FR-030): install the skill when it's absent, update it when its copy
	differs from the app's, and remove it after a confirmation that names the
	agents it serves. A file Orc Notes didn't write, or can't read, is left
	alone, so it offers no action. The core's rules apply, so a refusal (such as a skill folder that's a
	symbolic link) shows as the core says it, through `onmessage`.
-->
<script lang="ts">
	import { api, ApiError, type SkillStatus } from '$lib/api';
	import { harnessNames } from '$lib/format/harness.svelte';
	import { toasts } from '$lib/nav/toasts.svelte';
	import ActionButton from '../settings/ActionButton.svelte';

	let {
		skill,
		appVersion,
		describedby,
		only,
		onchange,
		onmessage
	}: {
		skill: SkillStatus;
		appVersion: string;
		/** The row's label, which says whose copy each button acts on. */
		describedby: string;
		/** Whether Orc Notes has no other copy installed, so removing this one stops every agent. */
		only: boolean;
		/** Reads the copies again, after a refused action too, since something else may have changed them. */
		onchange: () => void;
		/** What the last action left to say: that agents acknowledge it, or the core's refusal. */
		onmessage: (message: { kind: 'ack' | 'error'; text: string } | null) => void;
	} = $props();

	let busy = $state(false);
	let dialogId = $derived(`remove-${skill.folder}`);
	const dialog = () => document.getElementById(dialogId) as HTMLDialogElement | null;

	let name = $derived(harnessNames(skill.harnesses));
	let outdated = $derived(
		skill.installed && (skill.copy ? skill.copy === 'outdated' : skill.version !== appVersion)
	);

	async function run(action: 'install' | 'update' | 'remove') {
		busy = true;
		onmessage(null);
		try {
			if (action === 'install') await api.skillInstall(skill.folder);
			if (action === 'update') await api.skillUpdate(skill.folder);
			if (action === 'remove') await api.skillRemove(skill.folder);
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
		} catch (reason) {
			const message = ApiError.from(reason).message;
			onmessage({ kind: 'error', text: message });
			toasts.error(`Couldn't ${action} the ${name} skill: ${message}`);
		} finally {
			busy = false;
			onchange();
		}
	}

	function confirmRemove() {
		dialog()?.close();
		void run('remove');
	}
</script>

{#if skill.copy === 'foreign' || skill.copy === 'unreadable'}
	<!-- No action: only the person may move or remove someone else's file. -->
{:else if !skill.installed}
	<ActionButton primary disabled={busy} {describedby} onclick={() => run('install')}>
		Install
	</ActionButton>
{:else}
	{#if outdated}
		<ActionButton primary disabled={busy} {describedby} onclick={() => run('update')}>
			Update to {appVersion}
		</ActionButton>
	{/if}
	<ActionButton disabled={busy} {describedby} onclick={() => dialog()?.showModal()}>
		Remove…
	</ActionButton>
{/if}

<dialog id={dialogId} aria-labelledby={`${dialogId}-title`} aria-describedby={`${dialogId}-body`}>
	<h3 id={`${dialogId}-title`}>Remove the {name} skill?</h3>
	<p id={`${dialogId}-body`}>
		{#if skill.harnesses.length > 1}
			{name} share one copy, so this removes it for all of them.
		{/if}
		This deletes <code>{skill.path}</code>.
		{#if only}
			Orc Notes has no other copy installed, so until you install one again, the
			<code>orcnotes</code> CLI refuses every agent's writes, because they'd work without its instructions.
		{:else}
			Until it's installed again, the <code>orcnotes</code> CLI refuses writes by agents in {name},
			because they'd work without its instructions.
		{/if}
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
	/* A path has no spaces to break at. */
	code {
		font: var(--type-id);
		color: var(--text);
		overflow-wrap: anywhere;
	}
	.buttons {
		display: flex;
		justify-content: flex-end;
		gap: var(--space-2);
		margin-top: var(--space-5);
	}
</style>
