<!-- A switch that toggles a view setting, with an optional count. -->
<script lang="ts">
	let {
		label,
		pressed,
		count = null,
		onclick
	}: { label: string; pressed: boolean; count?: number | null; onclick: () => void } = $props();
</script>

<button class="toggle" type="button" aria-pressed={pressed} {onclick}>
	<span class={['switch', { on: pressed }]} aria-hidden="true"></span>{label}
	{#if count !== null}<span class="n">{count}</span>{/if}
</button>

<style>
	.toggle {
		flex: none;
		display: inline-flex;
		align-items: center;
		gap: var(--space-2);
		height: var(--control);
		padding: 0;
		border: 0;
		background: none;
		color: var(--text-2);
		font: inherit;
		cursor: pointer;
	}
	.toggle:hover {
		color: var(--text);
	}
	.toggle:focus-visible {
		outline: 2px solid var(--accent);
		outline-offset: 2px;
		border-radius: var(--radius-control);
	}
	.n {
		color: var(--text-3);
	}
	.switch {
		position: relative;
		width: 24px;
		height: 14px;
		border-radius: 7px;
		background: var(--line-2);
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
