<!-- A time shown relative to now, with the exact time on hover. -->
<script lang="ts">
	import { now } from './clock.svelte';
	import { exactTime, relativeTime } from './time';

	let { iso }: { iso: string } = $props();
</script>

<time datetime={iso} title={exactTime(iso)}>{relativeTime(iso, now())}</time>
