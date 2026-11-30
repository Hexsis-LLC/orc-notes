<script lang="ts">
	import { icons, type IconName } from './icons';

	let { name, size = 16 }: { name: IconName; size?: number } = $props();
</script>

<svg
	class="icon"
	viewBox="0 0 24 24"
	width={size}
	height={size}
	fill="none"
	stroke="currentColor"
	stroke-width="1.6"
	stroke-linecap="round"
	stroke-linejoin="round"
	aria-hidden="true"
>
	{#each icons[name] as [tag, attrs], i (i)}
		<svelte:element this={tag} xmlns="http://www.w3.org/2000/svg" {...attrs} />
	{/each}
</svg>

<style>
	.icon {
		flex: none;
	}
</style>
