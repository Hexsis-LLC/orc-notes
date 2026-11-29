<!-- The app's one polite live region (NFR-006). -->
<script lang="ts">
	import { announcements } from '$lib/nav/announce.svelte';
</script>

<div class="visually-hidden" role="status" aria-live="polite" aria-atomic="true">
	{announcements.message}
</div>
