<!--
	A session's name that opens its Overview tab, where the name stands in its
	own text (session-overview-harness FR-023). A row or card that is itself
	one link shows the name as plain text instead, so no link sits inside
	another. So does what's left of a session removed for good, which nothing
	can open.
-->
<script lang="ts">
	import { overviewPath } from './workspace/views';

	/** The name the core leaves a session removed for good (`removal::TITLE`). */
	const REMOVED = '(removed)';

	let { workspace, session }: { workspace: string; session: string } = $props();
</script>

{#if session === REMOVED}
	<span>{session}</span>
{:else}
	<!-- overviewPath resolves the route. -->
	<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -->
	<a class="session-link" href={overviewPath(workspace, session)}>{session}</a>
{/if}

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
