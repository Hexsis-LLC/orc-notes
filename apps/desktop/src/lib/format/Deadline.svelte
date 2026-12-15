<!--
	An entry's deadline and where it stands, kept current: "Due in 5 hours",
	"Overdue by 1 day", or, once the entry finished, "Met" or "Missed". A near
	deadline takes the accent and a passed or missed one the warning style
	(wake-triggers-deadlines FR-027, FR-028). `dated` leads with the deadline's
	local date and time; without it the exact time is on hover and for
	assistive technology. `nearAt`, when the read gives it, is when a later
	deadline comes within the workspace's warning, so it turns near on screen.
-->
<script lang="ts">
	import type { DeadlineState } from '$lib/api';
	import { now } from './clock.svelte';
	import { deadlineNow, dueText, exactTime, localDateTime } from './time';

	let {
		at,
		state,
		nearAt = null,
		dated = false
	}: { at: string; state: DeadlineState; nearAt?: string | null; dated?: boolean } = $props();

	let current = $derived(deadlineNow(state, at, now(), nearAt));
	let label = $derived(
		current === 'met' ? 'Met' : current === 'missed' ? 'Missed' : dueText(at, now())
	);
</script>

{#if dated}
	<time datetime={at} title={exactTime(at)}>{localDateTime(at)}</time>
	<span class="deadline" data-state={current}>{label}</span>
{:else}
	<span class="deadline" data-state={current} title={`Due ${exactTime(at)}`}>
		{label}<span class="visually-hidden">, due {exactTime(at)}</span>
	</span>
{/if}

<style>
	.deadline {
		white-space: nowrap;
	}
	/* Near is the accent, as what needs the person soon; passed and missed
	   take the warning style, the text colour at weight 500. */
	.deadline[data-state='near'] {
		color: var(--accent);
	}
	.deadline[data-state='passed'],
	.deadline[data-state='missed'] {
		color: var(--text);
		font-weight: 500;
	}
</style>
