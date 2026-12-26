<!-- The human note first, then the agent's notes: entry detail and Waiting on you share it. -->
<script lang="ts">
	import AgentNotes from './AgentNotes.svelte';
	import HumanNote from './HumanNote.svelte';

	let {
		note,
		body,
		workspace,
		entry,
		machine = null,
		session,
		harness = null,
		written = null,
		requested = false,
		focus = false,
		level = 2
	}: {
		note: string | null;
		body: string;
		workspace: string;
		entry: string;
		machine?: string | null;
		session: string;
		harness?: string | null;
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
		{machine}
		{session}
		{harness}
		{written}
		{requested}
		{focus}
		{level}
	/>
	<AgentNotes {body} {workspace} collapsed={note !== null} />
</div>

<style>
	.notes {
		display: flex;
		flex-direction: column;
		gap: var(--space-4);
	}
</style>
