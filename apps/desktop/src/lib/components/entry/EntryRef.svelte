<!-- A link to another entry: its ID, then its title when known. -->
<script lang="ts">
	import { resolve } from '$lib/nav/route';

	let {
		workspace,
		id,
		title = null
	}: { workspace: string; id: string; title?: string | null } = $props();
</script>

<a class="ref" href={resolve('/w/[workspace]/entry/[entry]', { workspace, entry: id })}>
	<span class="id">{id}</span>
	{#if title}<span class="title">{title}</span>{/if}
</a>

<style>
	.ref {
		display: flex;
		align-items: baseline;
		gap: var(--space-2);
		min-width: 0;
		text-decoration: none;
	}
	.id {
		flex: none;
		font: var(--type-id);
		color: var(--text-3);
	}
	.title {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.ref:hover .title {
		text-decoration: underline;
		text-underline-offset: 3px;
	}
</style>
