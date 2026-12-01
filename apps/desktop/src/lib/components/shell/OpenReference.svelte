<!--
	Open reference (Cmd+L): paste an orcnotes:// reference and go to what it
	names (FR-018). A reference that's malformed or names nothing shows a
	clear message, and the current view stays as it was.
-->
<script lang="ts">
	import Shortcut from '../Shortcut.svelte';
	import { openReference } from '$lib/nav/open';
	import Icon from '../Icon.svelte';

	let { focusRequest = 0 }: { focusRequest?: number } = $props();

	let value = $state('');
	let error = $state<string | null>(null);
	let busy = $state(false);

	/** Focuses the field each time a Cmd+L request arrives. */
	function focusOnRequest(input: HTMLInputElement) {
		if (focusRequest > 0) {
			input.focus();
			input.select();
		}
	}

	async function submit(event: SubmitEvent) {
		event.preventDefault();
		const input = (event.currentTarget as HTMLFormElement).querySelector('input');
		busy = true;
		const result = await openReference(value);
		busy = false;
		if (result.ok) {
			value = '';
			error = null;
			input?.blur();
		} else {
			error = result.error.message;
		}
	}

	function onkeydown(event: KeyboardEvent) {
		if (event.key === 'Escape') {
			value = '';
			error = null;
			(event.currentTarget as HTMLInputElement).blur();
		}
	}
</script>

<form class="open" onsubmit={submit}>
	<label class={['field', { invalid: error }]}>
		<Icon name="search" />
		<input
			{@attach focusOnRequest}
			bind:value
			{onkeydown}
			oninput={() => (error = null)}
			placeholder="Open reference"
			aria-label="Open reference"
			autocomplete="off"
			spellcheck="false"
			aria-invalid={error ? 'true' : undefined}
			aria-describedby={error ? 'open-reference-error' : undefined}
			disabled={busy}
		/>
		<Shortcut keys="Cmd+L" />
	</label>
	{#if error}
		<p class="error" id="open-reference-error" role="alert">{error}</p>
	{/if}
</form>

<style>
	/* A container, so a narrow field, as in the drawer's band, gives up its
	   shortcut hint and the placeholder reads whole (FR-009). */
	.open {
		container: open-reference / inline-size;
	}
	.field {
		height: 32px;
		display: flex;
		align-items: center;
		gap: var(--space-2);
		padding: 0 var(--space-2);
		border: 1px solid var(--line);
		border-radius: var(--radius-control);
		background: var(--bg);
		color: var(--text-3);
		cursor: text;
	}
	.field:focus-within {
		outline: 2px solid var(--accent);
		outline-offset: 1px;
	}
	.field.invalid {
		border-color: var(--line-2);
	}
	input {
		flex: 1;
		min-width: 0;
		padding: 0;
		border: 0;
		background: none;
		outline: none;
		color: var(--text);
		font: var(--type-base);
	}
	input:focus + :global(.shortcut) {
		visibility: hidden;
	}
	@container open-reference (max-width: 199.98px) {
		.field :global(.shortcut) {
			display: none;
		}
	}
	.error {
		margin: var(--space-2) var(--space-1) 0;
		font: var(--type-meta);
		color: var(--text-2);
	}
</style>
