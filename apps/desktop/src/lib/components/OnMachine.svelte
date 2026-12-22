<!--
	@component
	Says which other machine something is on, right after its name: "s1 on
	Omarchy" (sync-service FR-042). It shows nothing for the machine whose
	workspace the view shows. It starts with a space, so it sits in running
	text, never as a flex item of its own.
-->
<script lang="ts">
	let { machine }: { machine: string | null | undefined } = $props();
</script>

{#if machine}<span class="on-machine">{` on ${machine}`}</span>{/if}

<style>
	.on-machine {
		color: var(--text-3);
		font-weight: 400;
	}
</style>
