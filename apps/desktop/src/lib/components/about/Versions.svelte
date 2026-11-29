<!--
	The versions section (FR-021): the app's version, the ornotes CLI's version
	and path (or that none was found), and the skill's path and installed
	version per harness, with any difference pointed out.
-->
<script lang="ts">
	import type { SkillStatus } from '$lib/api';
	import { harnessName } from '$lib/format/harness';
	import { mismatchMessage } from './versions';

	let {
		versions
	}: {
		versions: {
			app: { version: string };
			cli: { found: boolean; version: string | null; path: string | null };
			skills: SkillStatus[];
		};
	} = $props();

	let mismatch = $derived(mismatchMessage(versions));
</script>

<section aria-labelledby="versions-title">
	<h2 id="versions-title">Versions</h2>
	{#if mismatch}<p class="mismatch" role="note">{mismatch}</p>{/if}
	<dl>
		<div class="kv">
			<dt>OR Notes app</dt>
			<dd><span class="v">{versions.app.version}</span></dd>
		</div>
		<div class="kv">
			<dt>ornotes CLI</dt>
			<dd>
				{#if versions.cli.found}
					<span class="v">{versions.cli.version}</span>
					<span class="path">{versions.cli.path}</span>
				{:else}
					<span class="none">
						No <code>ornotes</code> CLI found on your login shell's PATH. Run
						<code>task install</code> from an OR Notes checkout.
					</span>
				{/if}
			</dd>
		</div>
		{#each versions.skills as skill (skill.harness)}
			<div class="kv">
				<dt>{harnessName(skill.harness)} skill</dt>
				<dd>
					{#if skill.installed}
						<span class="v">{skill.version ?? 'unknown version'}</span>
					{:else}
						<span class="none">Not installed</span>
					{/if}
					<span class="path">{skill.path}</span>
				</dd>
			</div>
		{/each}
	</dl>
</section>

<style>
	h2 {
		margin: 0;
		font: 600 15px/24px var(--font-ui);
	}
	.mismatch {
		margin: var(--space-3) 0 0;
		padding: var(--space-3) var(--space-4);
		border: 1px solid var(--line-2);
		border-radius: var(--radius-card);
		background: var(--side);
		color: var(--text);
		text-wrap: pretty;
	}
	dl {
		margin: var(--space-3) 0 0;
		border-top: 1px solid var(--line);
	}
	.kv {
		display: grid;
		grid-template-columns: 160px minmax(0, 1fr);
		column-gap: var(--space-4);
		padding: 10px 0;
		border-bottom: 1px solid var(--line);
	}
	dt {
		color: var(--text-3);
	}
	dd {
		margin: 0;
		display: flex;
		align-items: baseline;
		gap: var(--space-3);
		min-width: 0;
	}
	.v {
		font-weight: 500;
	}
	.path {
		font: var(--type-id);
		color: var(--text-3);
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.none {
		color: var(--text-2);
		white-space: nowrap;
	}
	code {
		font: var(--type-id);
		color: var(--text);
	}
</style>
