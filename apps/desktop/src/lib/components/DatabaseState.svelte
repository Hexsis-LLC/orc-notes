<!--
	What the app says when the database isn't ready (FR-002): missing, at an
	older schema, or at a newer one, or blocked, when data from before the
	rename hasn't moved or finding the folder was refused. It stands in for
	the pages that read work; Add a project and Settings still open (issue
	#214). The app never creates, migrates, or backs up the database itself,
	so each screen says who does. A missing one gives the README's first
	steps in order, since `orcnotes init` alone refuses on a fresh install.
-->
<script lang="ts">
	import type { DatabaseStatus } from '$lib/api';
	import { resolve } from '$lib/nav/route';

	let { status }: { status: DatabaseStatus } = $props();

	const titles: Record<string, string> = {
		DATA_NOT_MOVED: 'Your OR Notes data hasn’t moved yet',
		DATA_MOVE_FAILED: 'Orc Notes couldn’t move your OR Notes data',
		DATA_FOLDERS_CONFLICT: 'Two databases: choose which to keep',
		ENV_VAR_RENAMED: 'Orc Notes was started with old settings'
	};

	/** Text with its backticked commands split out, to show them as code. */
	function parts(text: string): { code: boolean; text: string }[] {
		return text.split('`').map((part, index) => ({ code: index % 2 === 1, text: part }));
	}
</script>

{#snippet withCode(text: string)}
	{#each parts(text) as part, index (index)}
		{#if part.code}<code>{part.text}</code>{:else}{part.text}{/if}
	{/each}
{/snippet}

<section class="state" aria-labelledby="database-state-title">
	{#if status.state === 'missing'}
		<h1 id="database-state-title">No Orc Notes database yet</h1>
		<p>
			Orc Notes keeps its data in <code>{status.path}</code>, which doesn't exist yet. The CLI
			creates it as you set up your first repository: copy the
			<a href={resolve('/add-project')}>Add a project</a> prompt to an agent working there, or run these
			steps in order in a terminal.
		</p>
		<ol class="steps">
			<li>
				<code>orcnotes skills install --all</code>
				<span>
					installs the skill, so the agent knows how to use the CLI, whichever harness it runs in.
				</span>
			</li>
			<li>
				<code>orcnotes skills ack</code>
				<span>once the agent has read the skill. This creates the database.</span>
			</li>
			<li>
				<code>orcnotes init</code>
				<span>in the repository, to create its workspace.</span>
			</li>
		</ol>
		<p>This window picks the database up as soon as it exists.</p>
	{:else if status.state === 'older'}
		<h1 id="database-state-title">This database needs an upgrade</h1>
		<p>
			It uses schema {status.schema_version}, and this app reads schema {status.app_schema_version}.
			Run any <code>orcnotes</code> command to upgrade it, and the app opens it again by itself.
		</p>
	{:else if status.state === 'blocked'}
		<h1 id="database-state-title">
			{titles[status.code ?? ''] ?? 'Orc Notes can’t reach its data yet'}
		</h1>
		<p>{@render withCode(status.message ?? '')}</p>
		{#if status.detail}
			<p class="detail">{@render withCode(status.detail)}</p>
		{/if}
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
	.detail {
		font: var(--type-meta);
	}
	.steps {
		margin: var(--space-3) 0 0;
		padding-left: var(--space-5);
		color: var(--text-2);
	}
	.steps li + li {
		margin-top: var(--space-2);
	}
	.steps li::marker {
		font: var(--type-meta);
	}
	.steps span {
		text-wrap: pretty;
	}
	a {
		color: var(--text);
		text-underline-offset: 3px;
		text-decoration-color: var(--line-2);
	}
	code {
		font: var(--type-id);
		color: var(--text);
		background: var(--hover);
		padding: 2px var(--space-1);
		border-radius: 4px;
	}
</style>
