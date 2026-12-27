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
	import { harnessName } from '$lib/format/harness.svelte';
	import { setCrumbs } from '$lib/nav/current.svelte';
	import { toasts } from '$lib/nav/toasts.svelte';

	const harnesses = ['claude-code', 'codex', 'antigravity', 'grok-build', 't3-code'];
	/** The choice for a harness that isn't built in (session-overview-harness FR-028). */
	const OTHER = 'other';

	let harness = $state('claude-code');
	let otherId = $state('');
	let otherName = $state('');
	let repository = $state('');
	let session = $state('');
	let rule = $state(false);

	setCrumbs(() => [{ label: 'Add a project' }]);

	let other = $derived(harness === OTHER);
	// Another harness needs its ID and display name before the core can write its prompt.
	let incomplete = $derived(other && (!otherId.trim() || !otherName.trim()));

	// The prompt follows the choices as they change; the core writes it. An ID
	// alone goes to the core too, so a refused one shows before the name is typed.
	const result = live(() =>
		other && !otherId.trim()
			? Promise.resolve(null)
			: api.setupPrompt({
					harness: other ? otherId.trim() : harness,
					harness_name: other ? otherName.trim() || null : null,
					repository: repository.trim() || null,
					session: session.trim() || null,
					repository_rule: rule
				})
	);
	// The core's refusal names the option it refuses in `details.field`.
	let field = $derived(result.error?.details?.field ?? null);
	// Until both are given, only a refused ID shows.
	let shown = $derived(!incomplete || field === 'harness');
	let prompt = $derived(incomplete ? null : (result.value?.prompt ?? null));
	let error = $derived(shown ? (result.error?.message ?? null) : null);
	let refused = $derived(shown ? field : null);
	let idRefused = $derived(other && refused === 'harness');
	let nameRefused = $derived(other && refused === 'harness_name');
	let sessionRefused = $derived(refused === 'session');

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
					<label class={['segment', { on: other }]}>
						<input type="radio" name="harness" value={OTHER} bind:group={harness} />
						<span>Other harness</span>
					</label>
				</div>
			{/snippet}
		</SettingsRow>
		{#if other}
			<SettingsRow id="harness-id-label" label="Harness ID">
				{#snippet value()}
					<span class="stack">
						<input
							class="field mono"
							type="text"
							aria-labelledby="harness-id-label"
							aria-describedby={idRefused ? 'prompt-error' : 'harness-id-note'}
							aria-invalid={idRefused ? 'true' : undefined}
							maxlength="64"
							placeholder="pi-agent"
							spellcheck="false"
							autocomplete="off"
							bind:value={otherId}
						/>
						<span class="note" id="harness-id-note">
							Lowercase letters and digits joined by hyphens. The agent passes it to
							<code>--harness</code>.
						</span>
					</span>
				{/snippet}
			</SettingsRow>
			<SettingsRow id="harness-name-label" label="Display name">
				{#snippet value()}
					<input
						class="field"
						type="text"
						aria-labelledby="harness-name-label"
						aria-describedby={nameRefused ? 'prompt-error' : undefined}
						aria-invalid={nameRefused ? 'true' : undefined}
						maxlength="64"
						placeholder="Pi Agent"
						spellcheck="false"
						autocomplete="off"
						bind:value={otherName}
					/>
				{/snippet}
			</SettingsRow>
		{/if}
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
					aria-describedby={sessionRefused ? 'prompt-error' : undefined}
					aria-invalid={sessionRefused ? 'true' : undefined}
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
		{:else if incomplete}
			<p class="note">Give the harness's ID and display name, and the prompt registers it.</p>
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
		flex-wrap: wrap;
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
	.field.mono {
		font: var(--type-id);
	}
	.stack {
		display: flex;
		flex-direction: column;
		gap: var(--space-1);
	}
	.note {
		color: var(--text-3);
		text-wrap: pretty;
	}
	.prompt > .note {
		margin: 0 0 var(--space-2);
		padding: 0 var(--space-4);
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
