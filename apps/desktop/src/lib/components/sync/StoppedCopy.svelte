<!--
	@component
	A read-only copy of another machine that stopped, for people (issue #114):
	one plain line saying where, by the service's sequence, and what kind of
	stop it is, and the reason itself, which may be a long technical message,
	collapsed under Details. With `live`, only the line is a live region.
-->
<script lang="ts">
	import type { StopCause } from '$lib/api';
	import ReasonDetails from './ReasonDetails.svelte';

	let {
		name,
		seq,
		why,
		cause,
		live = false
	}: { name: string; seq: number; why: string; cause?: StopCause; live?: boolean } = $props();

	/** What kind of stop it is, in words; a stop from before its kind was recorded reads as any other. */
	let what = $derived.by(() => {
		switch (cause) {
			case 'unreadable':
				return "this version of Orc Notes can't read it. Updating Orc Notes usually fixes it.";
			case 'holds_differed':
				return "an earlier version of Orc Notes couldn't apply it. It starts again on its own.";
			default:
				return "this copy couldn't apply it. The details say why.";
		}
	});
</script>

<p class="line" role={live ? 'status' : undefined}>
	{name}'s copy stopped at the service's operation {seq}: {what}
</p>
<ReasonDetails {why} label={`Why the copy of ${name} stopped`} />

<style>
	.line {
		margin: 0;
		color: var(--text);
	}
</style>
