<!--
	Settings › General (close-to-menu-bar FR-009, FR-010): what closing the
	window does. Ask every time, the default, shows the close prompt; Keep
	running hides the window to the menu bar (the tray on Linux); Quit quits.
	Quitting itself always quits. On Linux with no bar showing the tray icon,
	closing quits whatever the setting, and the row says so. The prompt's
	Don't ask again changes it too, and this row follows.
-->
<script lang="ts">
	import { onMount } from 'svelte';
	import { api, ApiError, live, onCloseBehaviourChanged, type CloseBehaviour } from '$lib/api';
	import Icon from '$lib/components/Icon.svelte';
	import SettingsGroup from '$lib/components/settings/SettingsGroup.svelte';
	import SettingsRow from '$lib/components/settings/SettingsRow.svelte';
	import { toasts } from '$lib/nav/toasts.svelte';
	import { currentPlatform } from '$lib/platform';

	const closing = live(() => api.closeBehaviour());
	const linux = currentPlatform() === 'linux';

	const options: { value: CloseBehaviour; label: string }[] = [
		{ value: 'ask', label: 'Ask every time' },
		{
			value: 'keep_running',
			label: linux ? 'Keep running in the tray' : 'Keep running in the menu bar'
		},
		{ value: 'quit', label: 'Quit Orc Notes' }
	];

	const confirmations: Record<CloseBehaviour, string> = {
		ask: 'Closing the window now asks',
		keep_running: 'Closing the window now keeps Orc Notes running',
		quit: 'Closing the window now quits Orc Notes'
	};

	let error = $state<string | null>(null);
	let noTray = $derived(linux && closing.value?.can_keep_running === false);

	onMount(() => {
		// The close prompt's Don't ask again, or another Settings, changed it.
		const stop = onCloseBehaviourChanged(() => void closing.refetch()).catch(() => null);
		// Stopping fails only when the IPC behind it is already gone.
		return () => void stop.then((unlisten) => unlisten?.()).catch(() => {});
	});

	async function choose(select: HTMLSelectElement) {
		const value = select.value as CloseBehaviour;
		error = null;
		try {
			await api.setCloseBehaviour(value);
			toasts.show(confirmations[value]);
		} catch (reason) {
			error = ApiError.from(reason).message;
			toasts.error(`Couldn't change what closing the window does: ${error}`);
		} finally {
			await closing.refetch();
			// The stored choice may be the one shown before, which leaves the
			// select's own value unchanged: put it back.
			select.value = closing.value?.on_close ?? 'ask';
		}
	}
</script>

<SettingsGroup id="general-title" title="General">
	<SettingsRow id="close-label" label="Closing the window">
		{#snippet value()}
			<span>
				{linux
					? 'What closing the window and Ctrl+W do. Ctrl+Q always quits.'
					: 'What the close button and ⌘W do. ⌘Q always quits.'}
			</span>
			<span class="select">
				<select
					aria-labelledby="close-label"
					value={closing.value?.on_close ?? 'ask'}
					disabled={!closing.value}
					onchange={(event) => void choose(event.currentTarget)}
				>
					{#each options as option (option.value)}
						<option value={option.value}>{option.label}</option>
					{/each}
				</select>
				<Icon name="chevronDown" />
			</span>
		{/snippet}
		{#snippet note()}
			{#if noTray}
				<span>
					No bar is showing the tray icon, so closing the window quits Orc Notes. This setting
					applies once one does.
				</span>
			{/if}
			{#if error}<span class="error" role="alert">{error}</span>{/if}
		{/snippet}
	</SettingsRow>
</SettingsGroup>

<style>
	/* The select on a line of its own under the description, so it has the
	   value column's width at every window width. */
	.select {
		position: relative;
		display: flex;
		width: fit-content;
		max-width: 100%;
		margin-top: var(--space-2);
	}
	select {
		min-width: 0;
		max-width: 100%;
		height: var(--control);
		padding: 0 calc(var(--space-2) + 16px + var(--space-1)) 0 10px;
		border: 1px solid var(--line-2);
		border-radius: var(--radius-control);
		background: var(--bg);
		color: var(--text);
		font: 500 13px/20px var(--font-ui);
		text-overflow: ellipsis;
		appearance: none;
		cursor: pointer;
	}
	select:hover:not(:disabled) {
		background: var(--hover);
	}
	select:disabled {
		border-color: var(--line);
		color: var(--line-2);
		cursor: default;
	}
	select:focus-visible {
		outline: 2px solid var(--accent);
		outline-offset: 2px;
	}
	.select :global(.icon) {
		position: absolute;
		top: 50%;
		right: var(--space-2);
		transform: translateY(-50%);
		color: var(--text-3);
		pointer-events: none;
	}
	.error {
		display: block;
		color: var(--text-2);
	}
</style>
