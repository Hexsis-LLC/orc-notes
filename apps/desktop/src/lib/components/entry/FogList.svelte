<!--
	The fog attached to an entry (FR-026): open fog, and dismissed fog only
	when the person turns on "Show dismissed fog", marked dismissed with its
	reason. Promoted fog shows as the entry it became, among the children.
-->
<script lang="ts">
	import type { FogItem } from '$lib/api';
	import { dismissedFog } from '$lib/prefs/preferences.svelte';

	let { fog }: { fog: FogItem[] } = $props();

	let open = $derived(fog.filter((f) => f.resolution === null));
	let dismissed = $derived(fog.filter((f) => f.resolution === 'dismissed'));
	let shown = $derived(dismissedFog.show ? [...open, ...dismissed] : open);
</script>

<div class="fog">
	{#if shown.length === 0}
		<span class="none">None</span>
	{:else}
		<ul>
			{#each shown as item (item.id)}
				<li class={{ dismissed: item.resolution === 'dismissed' }}>
					<span class="id">{item.id}</span>
					<span class="text">
						<span>{item.title}</span>
						{#if item.resolution === 'dismissed'}
							<span class="reason">Dismissed{item.reason ? `: ${item.reason}` : ''}</span>
						{/if}
					</span>
				</li>
			{/each}
		</ul>
	{/if}
	{#if dismissed.length > 0}
		<button
			class="toggle"
			type="button"
			aria-pressed={dismissedFog.show}
			onclick={() => dismissedFog.set(!dismissedFog.show)}
		>
			<span class={['switch', { on: dismissedFog.show }]} aria-hidden="true"></span>Show dismissed
			fog
			<span class="n">{dismissed.length}</span>
		</button>
	{/if}
</div>

<style>
	.fog {
		display: flex;
		flex-direction: column;
		gap: var(--space-2);
		min-width: 0;
	}
	ul {
		list-style: none;
		margin: 0;
		padding: 0;
		display: flex;
		flex-direction: column;
		gap: var(--space-1);
	}
	li {
		display: flex;
		align-items: baseline;
		gap: var(--space-2);
	}
	.id {
		flex: none;
		font: var(--type-id);
		color: var(--text-3);
	}
	.text {
		display: flex;
		flex-direction: column;
	}
	.dismissed .text > span:first-child {
		color: var(--text-3);
	}
	.reason {
		font: var(--type-meta);
		color: var(--text-3);
	}
	.none {
		color: var(--text-3);
	}
	.toggle {
		display: inline-flex;
		align-items: center;
		gap: var(--space-2);
		padding: 0;
		border: 0;
		background: none;
		color: var(--text-2);
		font: var(--type-meta);
		cursor: pointer;
	}
	.toggle:hover {
		color: var(--text);
	}
	.n {
		color: var(--text-3);
	}
	.switch {
		width: 24px;
		height: 14px;
		border-radius: 7px;
		background: var(--line-2);
		position: relative;
		transition: background var(--fast) var(--ease-out);
	}
	.switch::after {
		content: '';
		position: absolute;
		left: 2px;
		top: 2px;
		width: 10px;
		height: 10px;
		border-radius: 50%;
		background: var(--bg);
		transition: transform var(--fast) var(--ease-out);
	}
	.switch.on {
		background: var(--text);
	}
	.switch.on::after {
		transform: translateX(10px);
	}
</style>
