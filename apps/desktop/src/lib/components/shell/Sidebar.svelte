<!--
	The app's sidebar: the Open reference field, the main navigation, the
	workspaces, and About and settings. 240 px wide on the side surface.
-->
<script lang="ts">
	import type { Snippet } from 'svelte';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import Icon from '../Icon.svelte';
	import type { IconName } from '../icons';

	type SidebarWorkspace = { name: string; count?: number | null };

	let {
		children,
		waitingCount = 0,
		workspaces = [],
		version = null
	}: {
		children?: Snippet;
		waitingCount?: number;
		workspaces?: SidebarWorkspace[];
		version?: string | null;
	} = $props();

	const main = [
		{ route: '/', label: 'Workspaces', icon: 'workspaces' },
		{ route: '/waiting', label: 'Waiting on you', icon: 'inbox' },
		{ route: '/instructions', label: 'Instructions', icon: 'book' }
	] as const satisfies readonly { route: string; label: string; icon: IconName }[];

	function current(href: string): boolean {
		const path = page.url.pathname;
		return href === '/' ? path === '/' : path === href || path.startsWith(`${href}/`);
	}
</script>

<aside class="side" aria-label="App">
	<!-- The traffic lights sit here, level with the toolbar; it drags the window. -->
	<div class="lights" data-tauri-drag-region></div>
	{#if children}{@render children()}{/if}

	<nav class="nav" aria-label="Main">
		{#each main as item (item.route)}
			{@const href = resolve(item.route)}
			<a
				class={['item', { on: current(href) }]}
				{href}
				aria-current={current(href) ? 'page' : undefined}
			>
				<Icon name={item.icon} />
				<span class="label">{item.label}</span>
				{#if item.route === '/waiting' && waitingCount > 0}
					<span class="badge">
						{waitingCount}<span class="visually-hidden"> waiting on you</span>
					</span>
				{/if}
			</a>
		{/each}
	</nav>

	{#if workspaces.length > 0}
		<h2 class="heading">Workspaces</h2>
		<nav class="nav" aria-label="Workspaces">
			{#each workspaces as workspace (workspace.name)}
				{@const href = resolve('/w/[workspace]', { workspace: workspace.name })}
				<a
					class={['item', { on: current(href) }]}
					{href}
					aria-current={current(href) ? 'page' : undefined}
				>
					<Icon name="folder" />
					<span class="label">{workspace.name}</span>
					{#if workspace.count}<span class="count">{workspace.count}</span>{/if}
				</a>
			{/each}
		</nav>
	{/if}

	<div class="foot">
		<a
			class={['item', { on: current(resolve('/about')) }]}
			href={resolve('/about')}
			aria-current={current(resolve('/about')) ? 'page' : undefined}
		>
			<Icon name="settings" />
			<span class="label">About and settings</span>
			{#if version}<span class="count">v{version}</span>{/if}
		</a>
	</div>
</aside>

<style>
	.side {
		display: flex;
		flex-direction: column;
		min-height: 0;
		padding: 0 var(--space-3) var(--space-3);
		background: var(--side);
		border-right: 1px solid var(--line);
	}
	/* The band macOS places the traffic lights in: the unified toolbar's height. */
	.lights {
		height: var(--titlebar);
		flex: none;
	}
	.nav {
		display: flex;
		flex-direction: column;
		gap: 2px;
		margin-top: var(--space-3);
	}
	.heading {
		margin: var(--space-5) var(--space-2) 0;
		font: 500 12px/16px var(--font-ui);
		color: var(--text-3);
	}
	.heading + .nav {
		margin-top: var(--space-2);
	}
	.item {
		height: var(--control);
		display: flex;
		align-items: center;
		gap: var(--space-2);
		padding: 0 var(--space-2);
		border-radius: var(--radius-control);
		color: var(--text-2);
		text-decoration: none;
	}
	.item:hover {
		background: var(--hover);
		color: var(--text);
	}
	.item.on {
		background: var(--sel);
		color: var(--text);
		font-weight: 500;
	}
	.label {
		flex: 1;
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.count {
		color: var(--text-3);
		font: var(--type-meta);
	}
	.badge {
		min-width: 20px;
		height: 20px;
		padding: 0 6px;
		border-radius: 10px;
		background: var(--accent);
		color: var(--accent-ink);
		font-weight: 600;
		line-height: 20px;
		text-align: center;
	}
	.foot {
		margin-top: auto;
	}
</style>
