<!-- An on-off switch for one setting, named by its row's label. -->
<script lang="ts">
	let {
		checked,
		labelledby,
		disabled = false,
		onchange
	}: {
		checked: boolean;
		labelledby: string;
		disabled?: boolean;
		onchange: (checked: boolean) => void;
	} = $props();
</script>

<button
	class={['switch', { on: checked }]}
	type="button"
	role="switch"
	aria-checked={checked}
	aria-labelledby={labelledby}
	{disabled}
	onclick={() => onchange(!checked)}
></button>

<style>
	.switch {
		position: relative;
		flex: none;
		width: 32px;
		height: 18px;
		padding: 0;
		border: 0;
		border-radius: 9px;
		background: var(--line-2);
		cursor: pointer;
		transition: background var(--fast) var(--ease-out);
	}
	.switch::after {
		content: '';
		position: absolute;
		left: 2px;
		top: 2px;
		width: 14px;
		height: 14px;
		border-radius: 50%;
		background: var(--bg);
		transition: transform var(--fast) var(--ease-out);
	}
	.switch.on {
		background: var(--text);
	}
	.switch.on::after {
		transform: translateX(14px);
	}
	.switch:disabled {
		opacity: 0.5;
		cursor: default;
	}
	.switch:focus-visible {
		outline: 2px solid var(--accent);
		outline-offset: 2px;
	}
</style>
