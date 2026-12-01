<!-- Says that instructions are read-only here, and who changes them (FR-030). -->
<script lang="ts">
	import Icon from '../Icon.svelte';
</script>

<span class="ro">
	<Icon name="lock" /><span>Read-only. Ask an agent to change instructions.</span>
</span>

<style>
	/* At the right of its header line, or on a line of its own when the
	   header wraps. */
	.ro {
		margin-left: auto;
		display: flex;
		align-items: center;
		gap: 6px;
		font: var(--type-meta);
		font-weight: 400;
		color: var(--text-3);
		white-space: nowrap;
	}
</style>
