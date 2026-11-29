<!-- A time shown relative to now, with the exact time on hover. -->
<script lang="ts">
	import { now } from './clock.svelte';
	import { exactTime, relativeTime, shortTime } from './time';

	let { iso, short = false }: { iso: string; short?: boolean } = $props();
</script>

<time datetime={iso} title={exactTime(iso)}>
	{short ? shortTime(iso, now()) : relativeTime(iso, now())}
</time>
