<!--
	The app's frame: the sidebar beside the main column, which holds the
	toolbar and the current screen.
-->
<script lang="ts">
	import type { Snippet } from 'svelte';

	let { sidebar, toolbar, children }: { sidebar: Snippet; toolbar: Snippet; children: Snippet } =
		$props();
</script>

<div class="app">
	{@render sidebar()}
	<main class="main">
		{@render toolbar()}
		<div class="screen" data-screen>
			{@render children()}
		</div>
	</main>
</div>

<style>
	.app {
		display: grid;
		grid-template-columns: var(--sidebar) minmax(0, 1fr);
		height: 100vh;
		overflow: hidden;
	}
	.main {
		display: flex;
		flex-direction: column;
		min-width: 0;
		min-height: 0;
		background: var(--bg);
	}
	.screen {
		flex: 1;
		min-height: 0;
		display: flex;
		flex-direction: column;
		overflow: hidden;
	}
</style>
