<!--
	A session's name that opens its Overview tab, where the name stands in its
	own text (session-overview-harness FR-023). A row or card that is itself
	one link shows the name as plain text instead, so no link sits inside
	another.
-->
<script lang="ts">
	import { overviewPath } from './workspace/views';

	let { workspace, session }: { workspace: string; session: string } = $props();
</script>

<!-- overviewPath resolves the route. -->
<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -->
<a class="session-link" href={overviewPath(workspace, session)}>{session}</a>

<style>
	.session-link {
		color: inherit;
		text-decoration: underline;
		text-decoration-color: var(--line-2);
		text-underline-offset: 3px;
	}
	.session-link:hover {
		color: var(--text);
		text-decoration-color: currentColor;
	}
</style>
