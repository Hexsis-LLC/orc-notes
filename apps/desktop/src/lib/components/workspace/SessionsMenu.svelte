<!--
	The workspace's sessions (FR-010): the open ones by default, the closed
	ones on request. Each shows its harness, last activity, unfinished
	entries, and open fog; choosing one sets the session filter, and each
	offers its Overview tab (session-overview-harness FR-023) and its Log tab
	(FR-031).
-->
<script lang="ts">
	import type { Session } from '$lib/api';
	import { harnessName } from '$lib/format/harness.svelte';
	import RelativeTime from '$lib/format/RelativeTime.svelte';
	import Icon from '../Icon.svelte';

	let {
		sessions,
		machines = {},
		selected = null,
		filterHref,
		overviewHref,
		logHref
	}: {
		sessions: Session[];
		/** Each session on another machine than the workspace's, with its name (sync-service FR-042). */
		machines?: Record<string, string>;
		selected?: string | null;
		filterHref: (session: string | null) => string;
		overviewHref: (session: string) => string;
		logHref: (session: string) => string;
	} = $props();

	let open = $state(false);
	let showClosed = $state(false);

	let openSessions = $derived(sessions.filter((s) => s.state === 'open'));
	let closedSessions = $derived(sessions.filter((s) => s.state === 'closed'));
	let shown = $derived(showClosed ? sessions : openSessions);

	function close() {
		open = false;
	}

	function onkeydown(event: KeyboardEvent) {
		if (event.key === 'Escape' && open) {
			close();
			document.getElementById('sessions-trigger')?.focus();
		}
	}

	function onfocusout(event: FocusEvent) {
		const menu = event.currentTarget as HTMLElement;
		if (!menu.contains(event.relatedTarget as Node | null)) close();
	}
</script>

<svelte:window {onkeydown} />

<div class="menu" {onfocusout}>
	<button
		id="sessions-trigger"
		class="trigger"
		type="button"
		aria-expanded={open}
		aria-controls="sessions-panel"
		onclick={() => (open = !open)}
	>
		<Icon name="session" />
		<span class="selected">{selected ?? 'All sessions'}</span>
		<span class="count">{openSessions.length} open</span>
		<Icon name="chevronDown" />
	</button>

	{#if open}
		<!-- The caller resolves every href this panel shows. -->
		<!-- eslint-disable svelte/no-navigation-without-resolve -->
		<div class="panel" id="sessions-panel">
			<ul>
				<li>
					<a class={['all', { on: selected === null }]} href={filterHref(null)} onclick={close}>
						All sessions
					</a>
				</li>
				{#each shown as session (session.name)}
					<li class="row">
						<a
							class={['name', { on: selected === session.name }]}
							href={filterHref(session.name)}
							aria-current={selected === session.name ? 'true' : undefined}
							onclick={close}
						>
							<span class="title">{session.name}</span>
							<span class="meta">
								<span>{harnessName(session.harness)}</span>
								{#if machines[session.name]}<span>on {machines[session.name]}</span>{/if}
								<span><b>{session.unfinished_count}</b> unfinished</span>
								<span><b>{session.fog_count}</b> fog</span>
								{#if session.state === 'closed'}<span>closed</span>{/if}
								{#if session.last_activity_at}
									<span>active <RelativeTime iso={session.last_activity_at} /></span>
								{/if}
							</span>
						</a>
						<a class="log" href={overviewHref(session.name)} onclick={close}>
							<Icon name="overview" /><span>Overview</span>
						</a>
						<a class="log" href={logHref(session.name)} onclick={close}>
							<Icon name="log" /><span>Log</span>
						</a>
					</li>
				{/each}
			</ul>
			{#if closedSessions.length > 0}
				<button class="closed" type="button" onclick={() => (showClosed = !showClosed)}>
					{showClosed ? 'Hide closed sessions' : `Show ${closedSessions.length} closed`}
				</button>
			{/if}
		</div>
		<!-- eslint-enable svelte/no-navigation-without-resolve -->
	{/if}
</div>

<style>
	.menu {
		position: relative;
		min-width: 0;
	}
	.trigger {
		max-width: 100%;
		height: var(--control);
		display: inline-flex;
		align-items: center;
		gap: var(--space-2);
		padding: 0 var(--space-2);
		border: 1px solid var(--line);
		border-radius: var(--radius-control);
		background: transparent;
		color: var(--text);
		white-space: nowrap;
		cursor: pointer;
	}
	.trigger:hover {
		border-color: var(--line-2);
	}
	.trigger :global(.icon) {
		color: var(--text-3);
	}
	.count {
		flex: none;
		color: var(--text-3);
		font: var(--type-meta);
	}
	/* A long session name truncates rather than pushing the menu out. */
	.selected {
		min-width: 0;
		max-width: 160px;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	@container workspace-bar (max-width: 359.98px) {
		.count {
			display: none;
		}
	}
	.panel {
		position: absolute;
		right: 0;
		top: calc(var(--control) + var(--space-1));
		z-index: 10;
		width: min(384px, 100vw - 2 * var(--gutter));
		padding: var(--space-2);
		background: var(--bg);
		border: 1px solid var(--line-2);
		border-radius: var(--radius-card);
	}
	ul {
		list-style: none;
		margin: 0;
		padding: 0;
		display: flex;
		flex-direction: column;
		gap: 2px;
	}
	/* Its name, then its Overview and its Log. */
	.row {
		display: grid;
		grid-template-columns: minmax(0, 1fr) auto auto;
		align-items: center;
		gap: var(--space-1);
	}
	.all,
	.name {
		display: flex;
		flex-direction: column;
		gap: 2px;
		padding: 6px var(--space-2);
		border-radius: var(--radius-control);
		text-decoration: none;
	}
	.all:hover,
	.name:hover {
		background: var(--hover);
	}
	.on {
		background: var(--sel);
	}
	.title {
		font-weight: 500;
	}
	.meta {
		display: flex;
		flex-wrap: wrap;
		gap: 0 var(--space-3);
		font: var(--type-meta);
		color: var(--text-3);
	}
	.meta b {
		color: var(--text-2);
		font-weight: 500;
	}
	.log {
		height: var(--control);
		display: inline-flex;
		align-items: center;
		gap: 6px;
		padding: 0 var(--space-2);
		border-radius: var(--radius-control);
		color: var(--text-2);
		text-decoration: none;
	}
	.log:hover {
		background: var(--hover);
		color: var(--text);
	}
	.closed {
		margin-top: var(--space-2);
		padding: var(--space-1) var(--space-2);
		border: 0;
		background: none;
		color: var(--text-2);
		cursor: pointer;
	}
	.closed:hover {
		color: var(--text);
	}
</style>
