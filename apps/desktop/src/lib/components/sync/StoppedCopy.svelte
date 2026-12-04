<!--
	@component
	A read-only copy of another machine that stopped, for people (issue #114):
	one plain line saying where, and the reason itself, which may be a long
	technical message, collapsed under Details in a block that wraps and
	scrolls inside itself, so nothing runs past the card.
-->
<script lang="ts">
	import Icon from '$lib/components/Icon.svelte';

	let { name, seq, why }: { name: string; seq: number; why: string } = $props();
</script>

<p class="line">
	Stopped at {name}'s operation {seq}: this version can't apply it yet. Updating Orc Notes usually
	fixes it.
</p>
<details class="detail">
	<summary>
		<span class="chev"><Icon name="chevronRight" /></span>
		<span>Details</span>
	</summary>
	<!-- Read-only text in a region that takes focus, so it scrolls by keyboard in WebKit. -->
	<!-- svelte-ignore a11y_no_noninteractive_tabindex -->
	<pre class="why" tabindex="0" aria-label={`Why the copy of ${name} stopped`}>{why}</pre>
</details>

<style>
	.line {
		margin: 0;
		color: var(--text);
	}
	.detail {
		min-width: 0;
		margin-top: var(--space-1);
	}
	summary {
		display: inline-flex;
		align-items: baseline;
		gap: var(--space-1);
		color: var(--text-2);
		font: var(--type-meta);
		cursor: pointer;
		list-style: none;
	}
	summary::-webkit-details-marker {
		display: none;
	}
	summary:hover {
		color: var(--text);
	}
	.chev {
		display: flex;
		align-self: center;
		color: var(--text-3);
		transition: transform var(--fast) var(--ease-out);
	}
	.detail[open] .chev {
		transform: rotate(90deg);
	}
	@media (prefers-reduced-motion: reduce) {
		.chev {
			transition: none;
		}
	}
	/* Wraps anywhere, since the reason may be one long line of JSON, and
	   scrolls inside itself past about ten lines. */
	.why {
		max-width: 100%;
		max-height: 168px;
		margin: var(--space-1) 0 0;
		padding: var(--space-2);
		overflow: auto;
		overscroll-behavior: contain;
		border: 1px solid var(--line);
		border-radius: var(--radius-control);
		background: var(--canvas);
		color: var(--text-2);
		font: var(--type-id);
		white-space: pre-wrap;
		overflow-wrap: anywhere;
	}
</style>
