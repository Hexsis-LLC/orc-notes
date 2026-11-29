<!-- The breadcrumb: each place links back, and the last is the current screen. -->
<script lang="ts">
	import type { Crumb } from '$lib/nav/current.svelte';
	import Icon from '../Icon.svelte';

	let { crumbs }: { crumbs: Crumb[] } = $props();
</script>

{#each crumbs as crumb, i (i)}
	{#if i > 0}<span class="sep" aria-hidden="true"><Icon name="chevronRight" /></span>{/if}
	{#if crumb.href && i < crumbs.length - 1}
		<!-- Each crumb's href is already resolved by the screen that set it. -->
		<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -->
		<a class="crumb" href={crumb.href}>{crumb.label}</a>
	{:else}
		<span class="crumb current" aria-current={i === crumbs.length - 1 ? 'page' : undefined}>
			{crumb.label}
		</span>
	{/if}
{/each}

<style>
	.crumb {
		color: var(--text-3);
		text-decoration: none;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	a.crumb:hover {
		color: var(--text);
	}
	.current {
		color: var(--text);
		font-weight: 500;
	}
	.sep {
		display: flex;
		color: var(--line-2);
	}
</style>
