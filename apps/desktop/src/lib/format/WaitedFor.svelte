<!--
	How long an entry has waited on the person, "Waiting 2 days", kept current,
	with the exact local time it began on hover and to assistive technology
	(wake-triggers-deadlines FR-027).
-->
<script lang="ts">
	import { now } from './clock.svelte';
	import { exactTime, waitedFor } from './time';

	let { since }: { since: string } = $props();
</script>

<time class="waited" datetime={since} title={`Since ${exactTime(since)}`}>
	{waitedFor(since, now())}<span class="visually-hidden">, since {exactTime(since)}</span>
</time>

<style>
	.waited {
		white-space: nowrap;
	}
</style>
