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
		written = null,
		requested = false,
		focus = false
	}: {
		note: string | null;
		body: string;
		workspace: string;
		entry: string;
		session: string;
		harness?: string | null;
		written?: { version: number; at: string } | null;
		requested?: boolean;
		focus?: boolean;
	} = $props();
</script>

<div class="notes">
	<HumanNote {note} {workspace} {entry} {session} {harness} {written} {requested} {focus} />
	<AgentNotes {body} collapsed={note !== null} />
</div>

<style>
	.notes {
		display: flex;
		flex-direction: column;
		gap: var(--space-4);
	}
</style>
