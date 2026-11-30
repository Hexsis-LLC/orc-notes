<!--
	Add a project (FR-046): a prompt a person copies to any agent, which sets
	Orc Notes up in a repository on this Mac. The choices only tailor the text,
	which the core writes; the app writes nothing and runs nothing.
-->
<script lang="ts">
	import { writeText } from '@tauri-apps/plugin-clipboard-manager';
	import { api, ApiError, live } from '$lib/api';
	import ActionButton from '$lib/components/settings/ActionButton.svelte';
	import SettingsGroup from '$lib/components/settings/SettingsGroup.svelte';
	import SettingsRow from '$lib/components/settings/SettingsRow.svelte';
	import Switch from '$lib/components/settings/Switch.svelte';
	import { harnessName } from '$lib/format/harness';
	import { setCrumbs } from '$lib/nav/current.svelte';
	import { toasts } from '$lib/nav/toasts.svelte';

	const harnesses = ['claude-code', 'codex', 't3-code'];

	let harness = $state('claude-code');
	let repository = $state('');
	let session = $state('');
	let rule = $state(false);

	setCrumbs(() => [{ label: 'Add a project' }]);

	// The prompt follows the choices as they change; the core writes it.
	const result = live(() =>
		api.setupPrompt({
			harness,
			repository: repository.trim() || null,
			session: session.trim() || null,
			repository_rule: rule
		})
	);
	let prompt = $derived(result.value?.prompt ?? null);
	let error = $derived(result.error?.message ?? null);

	async function copy() {
		if (!prompt || error) return;
		try {
			await writeText(prompt);
			toasts.show('Prompt copied', { glyph: 'check' });
		} catch (reason) {
			toasts.error(`Couldn't copy the prompt: ${ApiError.from(reason).message}`);
		}
	}
</script>

<div class="add">
	<header>
		<h1>Add a project</h1>
		<p class="sub">
			Copy this prompt to an agent working in the repository. It walks the agent through installing
			the CLI and the skill, creating the workspace, and starting a session. The app writes nothing
			itself.
		</p>
	</header>

	<SettingsGroup id="options-title" title="For this project">
		<SettingsRow id="harness-label" label="Harness">
			{#snippet value()}
				<div class="segments" role="radiogroup" aria-labelledby="harness-label">
					{#each harnesses as id (id)}
						<label class={['segment', { on: harness === id }]}>
							<input type="radio" name="harness" value={id} bind:group={harness} />
							<span>{harnessName(id)}</span>
						</label>
					{/each}
				</div>
			{/snippet}
		</SettingsRow>
		<SettingsRow id="repository-label" label="Repository">
			{#snippet value()}
				<input
					class="field"
					type="text"
					aria-labelledby="repository-label"
					placeholder="The one the agent is working in"
					spellcheck="false"
					autocomplete="off"
					bind:value={repository}
				/>
			{/snippet}
		</SettingsRow>
		<SettingsRow id="session-label" label="Session">
			{#snippet value()}
				<input
					class="field"
					type="text"
					aria-labelledby="session-label"
					aria-describedby={error ? 'prompt-error' : undefined}
					aria-invalid={error ? 'true' : undefined}
					placeholder="orchestrator"
					spellcheck="false"
					autocomplete="off"
					bind:value={session}
				/>
			{/snippet}
		</SettingsRow>
		<SettingsRow id="rule-label" label="Repository rule">
			{#snippet value()}
				<span id="rule-note">
					Have the agent add a short section to <code>AGENTS.md</code> or <code>CLAUDE.md</code> saying
					to use the Orc Notes skill and keep Orc Notes in sync.
				</span>
			{/snippet}
			{#snippet control()}
				<Switch labelledby="rule-label" checked={rule} onchange={(on) => (rule = on)} />
			{/snippet}
		</SettingsRow>
	</SettingsGroup>

	<section class="prompt" aria-labelledby="prompt-title">
		<div class="prompt-head">
			<h2 id="prompt-title">Prompt</h2>
			<ActionButton primary disabled={!prompt || !!error} onclick={() => void copy()}>
				Copy prompt
			</ActionButton>
		</div>
		{#if error}
			<p class="error" id="prompt-error" role="alert">{error}</p>
		{/if}
		<!-- Read-only text: a code block in a region that takes focus, so it scrolls by keyboard. -->
		<!-- svelte-ignore a11y_no_noninteractive_tabindex -->
		<pre
			class={['text', { stale: !!error }]}
			role="region"
			tabindex="0"
			aria-label="Setup prompt"><code>{prompt ?? ''}</code></pre>
	</section>
</div>

<style>
	.add {
		flex: 1;
		min-height: 0;
		overflow: auto;
		display: flex;
		flex-direction: column;
		gap: var(--space-6);
		padding: var(--space-6) var(--gutter) var(--space-7);
		max-width: calc(760px + 2 * var(--gutter));
	}
	header {
		display: flex;
		flex-direction: column;
		gap: var(--space-1);
	}
	h1 {
		margin: 0;
		font: var(--type-title);
		letter-spacing: -0.01em;
	}
	.sub {
		margin: 0;
		color: var(--text-3);
		text-wrap: pretty;
	}
	code {
		font: var(--type-id);
		color: var(--text);
	}
	.segments {
		display: inline-flex;
		padding: 2px;
		gap: 2px;
		border: 1px solid var(--line);
		border-radius: var(--radius-control);
	}
	.segment {
		position: relative;
		display: inline-flex;
		align-items: center;
		height: calc(var(--control) - 6px);
		padding: 0 var(--space-3);
		border-radius: 4px;
		color: var(--text-2);
		cursor: pointer;
	}
	.segment input {
		position: absolute;
		opacity: 0;
		pointer-events: none;
	}
	.segment:hover {
		background: var(--hover);
	}
	.segment.on {
		background: var(--sel);
		color: var(--text);
		font-weight: 500;
	}
	.segment:has(input:focus-visible) {
		outline: 2px solid var(--accent);
		outline-offset: 1px;
	}
	.field {
		width: 100%;
		max-width: 360px;
		height: var(--control);
		padding: 0 var(--space-2);
		border: 1px solid var(--line);
		border-radius: var(--radius-control);
		background: transparent;
		color: var(--text);
		font: inherit;
	}
	.field::placeholder {
		color: var(--text-3);
	}
	.field:focus-visible {
		outline: 2px solid var(--accent);
		outline-offset: 1px;
	}
	.field[aria-invalid='true'] {
		border-color: var(--accent);
	}
	.prompt-head {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: var(--space-4);
		margin-bottom: var(--space-2);
		padding: 0 var(--space-4);
	}
	h2 {
		margin: 0;
		font: 600 13px/20px var(--font-ui);
		color: var(--text-2);
	}
	.error {
		margin: 0 0 var(--space-2);
		padding: 0 var(--space-4);
		color: var(--accent);
	}
	.text {
		margin: 0;
		padding: var(--space-4);
		border: 1px solid var(--line);
		border-radius: var(--radius-card);
		background: var(--side);
		font: 400 12px/20px var(--font-mono);
		color: var(--text);
		white-space: pre-wrap;
		overflow-wrap: anywhere;
	}
	.text:focus-visible {
		outline: 2px solid var(--accent);
		outline-offset: 2px;
	}
	.text.stale {
		opacity: 0.5;
	}
</style>
