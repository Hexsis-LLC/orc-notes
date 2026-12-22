<!-- The human note first, then the agent's notes: entry detail and Waiting on you share it. -->
<script lang="ts">
	import AgentNotes from './AgentNotes.svelte';
	import HumanNote from './HumanNote.svelte';

	let {
		note,
		body,
		workspace,
		entry,
		session,
		harness = null,
		machine = null,
		written = null,
		requested = false,
		focus = false,
		level = 2
	}: {
		note: string | null;
		body: string;
		workspace: string;
		entry: string;
		session: string;
		harness?: string | null;
		/** The other machine its session runs on, by name. */
		machine?: string | null;
		written?: { version: number; at: string } | null;
		requested?: boolean;
		focus?: boolean;
		level?: 2 | 3 | 4;
	} = $props();
</script>

<div class="notes">
	<HumanNote
		{note}
		{workspace}
		{entry}
		{session}
		{harness}
		{machine}
		{written}
		{requested}
		{focus}
		{level}
	/>
	<AgentNotes {body} collapsed={note !== null} />
</div>

<style>
	.notes {
		display: flex;
		flex-direction: column;
		gap: var(--space-4);
	}
</style>
