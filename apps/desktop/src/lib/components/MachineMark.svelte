<!--
	Whose an item is, where it's another machine's and so read-only here
	(sync-service FR-030, FR-064): "On <machine>, read-only", quieter than the
	item's name. This machine's own items, and an unlinked workspace's, show
	nothing.
-->
<script lang="ts">
	import type { Marks } from '$lib/api';

	let { item }: { item: Marks } = $props();

	let label = $derived(
		item.workspace !== undefined && item.read_only
			? `On ${item.machine?.name ?? 'another machine'}, read-only`
			: null
	);
</script>

{#if label}<span class="machine" title={label}>{label}</span>{/if}

<style>
	.machine {
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
		font: var(--type-meta);
		color: var(--text-3);
	}
</style>
