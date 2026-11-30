<!--
	What the app says when the database isn't ready (FR-002): missing, at an
	older schema, or at a newer one. The app never creates, migrates, or
	backs up the database itself, so each screen says who does.
-->
<script lang="ts">
	import type { DatabaseStatus } from '$lib/api';

	let { status }: { status: DatabaseStatus } = $props();
</script>

<section class="state" aria-labelledby="database-state-title">
	{#if status.state === 'missing'}
		<h1 id="database-state-title">No Orc Notes database yet</h1>
		<p>
			Orc Notes keeps its data in <code>{status.path}</code>, which doesn't exist yet. Run
			<code>orcnotes init</code> in a repository to create it. This window picks it up as soon as it exists.
		</p>
	{:else if status.state === 'older'}
		<h1 id="database-state-title">This database needs an upgrade</h1>
		<p>
			It uses schema {status.schema_version}, and this app reads schema {status.app_schema_version}.
			Run any <code>orcnotes</code> command to upgrade it, and the app opens it again by itself.
		</p>
	{:else if status.state === 'newer'}
		<h1 id="database-state-title">This database is newer than the app</h1>
		<p>
			It uses schema {status.schema_version}, and this app reads up to schema
			{status.app_schema_version}. Update Orc Notes to read it.
		</p>
	{/if}
</section>

<style>
	.state {
		padding: var(--space-6) var(--gutter);
		max-width: calc(65ch + 2 * var(--gutter));
	}
	h1 {
		margin: 0;
		font: var(--type-title);
		letter-spacing: -0.01em;
	}
	p {
		margin: var(--space-3) 0 0;
		color: var(--text-2);
		text-wrap: pretty;
	}
	code {
		font: var(--type-id);
		color: var(--text);
		background: var(--hover);
		padding: 2px var(--space-1);
		border-radius: 4px;
	}
</style>
