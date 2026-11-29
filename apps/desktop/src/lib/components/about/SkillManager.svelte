<!--
	Skill management (FR-022): install the skill when it's absent, update it
	when its version differs from the app's, and remove it after a
	confirmation. The core's rules apply, so a refusal (such as a skill folder
	that's a symbolic link) shows as the core says it.
-->
<script lang="ts">
	import { api, ApiError, type SkillStatus } from '$lib/api';
	import { announce } from '$lib/nav/announce.svelte';
	import { harnessName } from '$lib/format/harness';

	let {
		skill,
		appVersion,
		onchange
	}: { skill: SkillStatus; appVersion: string; onchange: () => void } = $props();

	let busy = $state(false);
	let error = $state<string | null>(null);
	/** After an install or update, the CLI holds writes until an agent acknowledges it (ADR 0006). */
	let ackNeeded = $state(false);
	let dialogId = $derived(`remove-${skill.harness}`);
	const dialog = () => document.getElementById(dialogId) as HTMLDialogElement | null;

	let name = $derived(harnessName(skill.harness));
	let outdated = $derived(skill.installed && skill.version !== appVersion);

	async function run(action: 'install' | 'update' | 'remove') {
		busy = true;
		error = null;
		try {
			if (action === 'install') await api.skillInstall(skill.harness);
			if (action === 'update') await api.skillUpdate(skill.harness);
			if (action === 'remove') await api.skillRemove(skill.harness);
			ackNeeded = action !== 'remove';
			announce(
				action === 'remove'
					? `Removed the ${name} skill`
					: `The ${name} skill is now at ${appVersion}. Agents reread it and run ornotes skills ack before their next write.`
			);
			onchange();
		} catch (reason) {
			error = ApiError.from(reason).message;
		} finally {
			busy = false;
		}
	}

	function confirmRemove() {
		dialog()?.close();
		void run('remove');
	}
</script>

<div class="manage">
	<span class="name">{name} skill</span>
	<span class="actions">
		{#if !skill.installed}
			<button class="primary" type="button" disabled={busy} onclick={() => run('install')}>
				Install
			</button>
		{:else}
			{#if outdated}
				<button class="primary" type="button" disabled={busy} onclick={() => run('update')}>
					Update to {appVersion}
				</button>
			{/if}
			<button type="button" disabled={busy} onclick={() => dialog()?.showModal()}>Remove…</button>
		{/if}
	</span>
	{#if ackNeeded}
		<p class="note">
			Agents reread the skill and run <code>ornotes skills ack</code> before their next write; the CLI
			holds writes until then.
		</p>
	{/if}
	{#if error}<p class="error" role="alert">{error}</p>{/if}
</div>

<dialog id={dialogId} aria-labelledby={`${dialogId}-title`} aria-describedby={`${dialogId}-body`}>
	<h3 id={`${dialogId}-title`}>Remove the {name} skill?</h3>
	<p id={`${dialogId}-body`}>
		This deletes <code>{skill.path}</code>. Until it's installed again, the <code>ornotes</code> CLI refuses
		agents' writes, because they'd work without its instructions.
	</p>
	<div class="buttons">
		<button type="button" onclick={() => dialog()?.close()}>Keep it</button>
		<button class="danger" type="button" onclick={confirmRemove}>Remove</button>
	</div>
</dialog>

<style>
	.manage {
		display: grid;
		grid-template-columns: 160px minmax(0, 1fr);
		column-gap: var(--space-4);
		align-items: center;
		padding: 10px 0;
		border-bottom: 1px solid var(--line);
	}
	.name {
		color: var(--text-3);
	}
	.actions {
		display: flex;
		gap: var(--space-2);
	}
	button {
		height: var(--control);
		padding: 0 10px;
		border: 1px solid var(--line-2);
		border-radius: var(--radius-control);
		background: var(--bg);
		font-weight: 500;
		cursor: pointer;
	}
	button:hover:not(:disabled) {
		background: var(--hover);
	}
	button:disabled {
		color: var(--text-3);
		cursor: default;
	}
	.primary {
		border-color: var(--text);
		background: var(--text);
		color: var(--bg);
	}
	.primary:hover:not(:disabled) {
		background: var(--text-2);
	}
	.note {
		grid-column: 2;
		margin: var(--space-2) 0 0;
		font: var(--type-meta);
		color: var(--text-2);
	}
	.error {
		grid-column: 2;
		margin: var(--space-2) 0 0;
		color: var(--text);
	}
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
	.danger {
		border-color: var(--text);
		background: var(--text);
		color: var(--bg);
	}
</style>
