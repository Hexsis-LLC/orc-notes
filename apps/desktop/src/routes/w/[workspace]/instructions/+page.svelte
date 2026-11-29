<script lang="ts">
	import { page } from '$app/state';
	import { api, live } from '$lib/api';
	import Icon from '$lib/components/Icon.svelte';
	import InstructionRows from '$lib/components/instructions/InstructionRows.svelte';
	import ReadOnlyNote from '$lib/components/instructions/ReadOnlyNote.svelte';
	import WorkflowReference from '$lib/components/instructions/WorkflowReference.svelte';
	import '$lib/components/instructions/instructions.css';
	import { setCurrentTarget } from '$lib/nav/current.svelte';

	let name = $derived(page.params.workspace ?? '');
	let focus = $derived(page.url.searchParams.get('focus'));
	const result = live(() => api.workspaceInstructions(page.params.workspace ?? ''), {
		key: () => page.params.workspace
	});

	setCurrentTarget(() => ({ kind: 'workspace', workspace: name }));
</script>

<div class="instructions">
	<div class="head" aria-hidden="true">
		<span>ID</span><span>Instruction</span><span>Cadence</span><span></span>
	</div>
	{#if result.error && !result.value}
		<p class="none">Couldn't read the instructions: {result.error.message}</p>
	{:else if result.value}
		<section aria-labelledby="workspace-instructions">
			<h2 class="group" id="workspace-instructions">
				<Icon name="book" /><span>Workspace instructions</span>
				<span class="n">{result.value.instructions.length}</span>
				<ReadOnlyNote />
			</h2>
			{#if result.value.instructions.length === 0}
				<p class="none">No workspace instructions.</p>
			{:else}
				<InstructionRows instructions={result.value.instructions} workspace={name} {focus} />
			{/if}
		</section>
		<section aria-labelledby="workflow-reference">
			<h2 class="group" id="workflow-reference">
				<Icon name="list" /><span>Workflow reference</span>
				<span class="n">{result.value.workflows.length}</span>
				<span class="sub">Generated from the live workflows</span>
			</h2>
			<WorkflowReference workflows={result.value.workflows} />
		</section>
	{/if}
</div>
