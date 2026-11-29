<script lang="ts">
	import { api, live } from '$lib/api';
	import SkillManager from '$lib/components/about/SkillManager.svelte';
	import Versions from '$lib/components/about/Versions.svelte';
	import { setCrumbs } from '$lib/nav/current.svelte';

	const versions = live(() => api.appVersions());

	setCrumbs(() => [{ label: 'About and settings' }]);
</script>

<div class="about">
	<header>
		<h1>About and settings</h1>
		<p class="sub">OR Notes, a read-only view of what your orchestrators track</p>
	</header>

	{#if versions.error && !versions.value}
		<p class="sub">Couldn't read the versions: {versions.error.message}</p>
	{:else if versions.value}
		<Versions versions={versions.value} />
		<section aria-labelledby="skill-title">
			<h2 id="skill-title">Skill</h2>
			<p class="sub">
				The OR Notes skill tells agents how to use the CLI. Changing it here touches only the skill
				copy, never your workspaces.
			</p>
			<div class="list">
				{#each versions.value.skills as skill (skill.harness)}
					<SkillManager
						{skill}
						appVersion={versions.value.app.version}
						onchange={() => void versions.refetch()}
					/>
				{/each}
			</div>
		</section>
	{/if}
</div>

<style>
	.about {
		flex: 1;
		min-height: 0;
		overflow: auto;
		display: flex;
		flex-direction: column;
		gap: var(--space-6);
		padding: var(--space-6) var(--gutter) var(--space-7);
		max-width: calc(720px + 2 * var(--gutter));
	}
	header {
		display: flex;
		align-items: baseline;
		gap: var(--space-3);
	}
	h1 {
		margin: 0;
		font: var(--type-title);
		letter-spacing: -0.01em;
	}
	h2 {
		margin: 0;
		font: 600 15px/24px var(--font-ui);
	}
	.sub {
		margin: 0;
		color: var(--text-3);
	}
	section .sub {
		margin-top: var(--space-1);
	}
	.list {
		margin-top: var(--space-3);
		border-top: 1px solid var(--line);
	}
</style>
