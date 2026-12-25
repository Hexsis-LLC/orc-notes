<!--
	The filter bar (FR-009): session, workflow, status group, status, needing
	you, text, and whether done or deleted entries show. It reads and writes
	the URL's search parameters through the filter model, so the view's URL
	always matches its ADR 0003 filtered-view reference.
-->
<script lang="ts">
	import { goto } from '$app/navigation';
	import type { Snippet } from 'svelte';
	import type { Filter, Group, Session, Workflow } from '$lib/api';
	import { filterToSearch } from '$lib/nav/filter';
	import { itemKey, localId } from '$lib/nav/machine';
	import Icon from '../Icon.svelte';
	import { groupLabels, groupOrder } from './state';

	let {
		filter,
		path,
		workspace = '',
		pathOf = () => path,
		sessions,
		workflows,
		end
	}: {
		filter: Filter;
		path: string;
		/** The open workspace's key. */
		workspace?: string;
		/** The view's route in another machine's workspace, by its key, whose session may be chosen. */
		pathOf?: (workspace: string) => string;
		sessions: Session[];
		workflows: Workflow[];
		/** Replaces the done and deleted toggles, as the map does. */
		end?: Snippet;
	} = $props();

	let statuses = $derived.by(() => {
		const chosen = workflows.filter((w) => !filter.workflow || w.name === filter.workflow);
		return [...new Set(chosen.flatMap((w) => w.statuses.map((s) => s.name)))];
	});

	/** A session's option: a shared workspace's machines may repeat a name (sync-service FR-064). */
	const optionOf = (session: Session) => localId(workspace, session, session.name);
	/** Whose a session is, in a shared workspace. */
	const on = (session: Session) =>
		session.workspace !== undefined && session.machine ? ` on ${session.machine.name}` : '';

	function apply(next: Filter, at = path) {
		// path is the current view's resolved route; the search is the filter model's.
		// eslint-disable-next-line svelte/no-navigation-without-resolve
		void goto(at + filterToSearch(next), { replaceState: true, keepFocus: true, noScroll: true });
	}

	/** Another machine's session shows in its own workspace, which has no parent chosen here. */
	function choose(option: string) {
		const session = sessions.find((s) => optionOf(s) === option);
		const its = session ? itemKey(workspace, session) : workspace;
		if (its === workspace) set('session', session?.name);
		else apply({ ...filter, session: session?.name, parent: undefined }, pathOf(its));
	}

	function set<K extends keyof Filter>(key: K, value: Filter[K] | undefined) {
		const next = { ...filter, [key]: value || undefined };
		// A status belongs to a workflow: drop it when the workflow changes.
		if (key === 'workflow') next.status = undefined;
		apply(next);
	}

	let timer: ReturnType<typeof setTimeout> | undefined;
	function ontext(event: Event) {
		const value = (event.currentTarget as HTMLInputElement).value;
		clearTimeout(timer);
		timer = setTimeout(() => set('text', value.trim() || undefined), 200);
	}
</script>

<div class="filters" role="search" aria-label="Filter entries">
	<label class={['sel', { set: filter.session }]}>
		<span class="k">Session</span>
		<span class="v">{filter.session ?? 'Any'}</span>
		<select value={filter.session ?? ''} onchange={(e) => choose(e.currentTarget.value)}>
			<option value="">Any</option>
			{#each sessions as session (optionOf(session))}
				<option value={optionOf(session)}>
					{session.name}{on(session)}{session.state === 'closed' ? ' (closed)' : ''}
				</option>
			{/each}
		</select>
		<Icon name="chevronDown" />
	</label>
	<label class={['sel', { set: filter.workflow }]}>
		<span class="k">Workflow</span>
		<span class="v">{filter.workflow ?? 'Any'}</span>
		<select value={filter.workflow ?? ''} onchange={(e) => set('workflow', e.currentTarget.value)}>
			<option value="">Any</option>
			{#each workflows as workflow (workflow.name)}
				<option value={workflow.name}>{workflow.name}</option>
			{/each}
		</select>
		<Icon name="chevronDown" />
	</label>
	<label class={['sel', { set: filter.group }]}>
		<span class="k">Group</span>
		<span class="v">{filter.group ? groupLabels[filter.group] : 'Any'}</span>
		<select
			value={filter.group ?? ''}
			onchange={(e) => set('group', (e.currentTarget.value || undefined) as Group | undefined)}
		>
			<option value="">Any</option>
			{#each groupOrder as group (group)}
				<option value={group}>{groupLabels[group]}</option>
			{/each}
		</select>
		<Icon name="chevronDown" />
	</label>
	<label class={['sel', { set: filter.status }]}>
		<span class="k">Status</span>
		<span class="v">{filter.status ?? 'Any'}</span>
		<select value={filter.status ?? ''} onchange={(e) => set('status', e.currentTarget.value)}>
			<option value="">Any</option>
			{#each statuses as status (status)}
				<option value={status}>{status}</option>
			{/each}
		</select>
		<Icon name="chevronDown" />
	</label>
	<button
		class={['chip', { set: filter.needs_human }]}
		type="button"
		aria-pressed={filter.needs_human === true}
		onclick={() => set('needs_human', !filter.needs_human)}
	>
		<Icon name="person" /><span>Needs you</span>
	</button>
	<label class="search">
		<Icon name="search" />
		<input
			type="search"
			value={filter.text ?? ''}
			oninput={ontext}
			placeholder="Filter by text"
			aria-label="Filter by text"
			spellcheck="false"
		/>
	</label>
	<span class="grow"></span>
	<span class="end">
		{#if end}
			{@render end()}
		{:else}
			<button
				class="toggle"
				type="button"
				aria-pressed={filter.all === true}
				onclick={() => set('all', !filter.all)}
			>
				<span class={['switch', { on: filter.all }]} aria-hidden="true"></span>Show done
			</button>
			<button
				class="toggle"
				type="button"
				aria-pressed={filter.deleted === true}
				onclick={() => set('deleted', !filter.deleted)}
			>
				<span class={['switch', { on: filter.deleted }]} aria-hidden="true"></span>Show deleted
			</button>
		{/if}
	</span>
</div>

<style>
	/* One 48 px row at normal widths. When the filters don't fit, the text
	   filter gives way first, then the row wraps onto a second line, as a Mac
	   toolbar does, with the toggles kept at the right: never a scrollbar. */
	.filters {
		min-height: 48px;
		flex: none;
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: var(--space-2);
		padding: 10px var(--gutter);
		border-bottom: 1px solid var(--line);
		white-space: nowrap;
	}
	.filters > :not(.grow) {
		flex: none;
	}
	.filters > .search {
		flex: 0 1 200px;
		min-width: 140px;
	}
	.end {
		display: inline-flex;
		align-items: center;
		gap: var(--space-4);
	}
	.sel,
	.chip,
	.search {
		height: var(--control);
		display: inline-flex;
		align-items: center;
		gap: 6px;
		border: 1px solid var(--line);
		border-radius: var(--radius-control);
		background: transparent;
		color: var(--text-2);
	}
	.sel {
		position: relative;
		padding: 0 var(--space-2) 0 10px;
	}
	.sel:hover,
	.chip:hover {
		border-color: var(--line-2);
	}
	.sel.set,
	.chip.set {
		border-color: var(--line-2);
		background: var(--hover);
	}
	.sel:focus-within,
	.search:focus-within {
		outline: 2px solid var(--accent);
		outline-offset: 1px;
	}
	.k {
		color: var(--text-3);
	}
	.v {
		max-width: 160px;
		overflow: hidden;
		text-overflow: ellipsis;
		color: var(--text);
	}
	/* The native select sits invisibly over the control, so the control sizes
	   to its value and keeps the select's keyboard and screen-reader behaviour. */
	select {
		position: absolute;
		inset: 0;
		width: 100%;
		opacity: 0;
		appearance: none;
		font: inherit;
		cursor: pointer;
	}
	.sel :global(.icon) {
		color: var(--text-3);
		pointer-events: none;
	}
	.chip {
		padding: 0 10px;
		cursor: pointer;
	}
	.chip.set {
		color: var(--text);
	}
	.search {
		padding: 0 10px;
		color: var(--text-3);
	}
	.search input {
		flex: 1;
		min-width: 0;
		padding: 0;
		border: 0;
		background: none;
		outline: none;
		font: inherit;
		color: var(--text);
	}
	.search input::-webkit-search-cancel-button {
		display: none;
	}
	.grow {
		flex: 1;
	}
	.toggle {
		height: var(--control);
		display: inline-flex;
		align-items: center;
		gap: var(--space-2);
		padding: 0;
		border: 0;
		background: none;
		color: var(--text-2);
		cursor: pointer;
	}
	.toggle:hover {
		color: var(--text);
	}
	.switch {
		width: 24px;
		height: 14px;
		border-radius: 7px;
		background: var(--line-2);
		position: relative;
		transition: background var(--fast) var(--ease-out);
	}
	.switch::after {
		content: '';
		position: absolute;
		left: 2px;
		top: 2px;
		width: 10px;
		height: 10px;
		border-radius: 50%;
		background: var(--bg);
		transition: transform var(--fast) var(--ease-out);
	}
	.switch.on {
		background: var(--text);
	}
	.switch.on::after {
		transform: translateX(10px);
	}
</style>
