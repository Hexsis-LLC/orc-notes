<!--
	One workspace card (FR-004): its name and where it lives on this machine,
	last activity, open sessions, and entries waiting on you, with copy link.
	On a connected machine it also names the machines the workspace is on,
	collapsed behind their count, each with its location there
	(workspace-locations FR-006). Another machine's workspace names its
	machine and says it's read-only here, and this machine's says "This
	machine" while the list holds other machines' too. The card names every
	open session with its harness, and each machine's row opens that
	machine's workspace (sync-service FR-030). One shared with other machines
	names them, and the machine another's session runs on; a machine that
	shares it has no copy to open (FR-042). The whole card opens the
	workspace. Its columns line up with every other card's.
-->
<script lang="ts">
	import { resolve } from '$lib/nav/route';
	import type { MachinePlace, WorkspaceCard } from '$lib/api';
	import RelativeTime from '$lib/format/RelativeTime.svelte';
	import { harnessName } from '$lib/format/harness.svelte';
	import { locationKind as kindLabel, NO_LOCATION, NO_LOCATION_WHY } from '$lib/format/location';
	import CopyLink from './CopyLink.svelte';
	import Icon from './Icon.svelte';
	import OnMachine from './OnMachine.svelte';
	import SessionLink from './SessionLink.svelte';
	import StatusGlyph from './StatusGlyph.svelte';
	import { keyFor, workspaceKey } from '$lib/nav/machine';
	import { elsewhere, sharedWith } from './workspace/machines';

	let {
		workspace,
		labelled = false
	}: {
		workspace: WorkspaceCard;
		/** Whether other machines' cards are listed too, so this machine's is labelled. */
		labelled?: boolean;
	} = $props();

	const listId = $props.id();
	let open = $state(false);

	/** Named only once the machine is connected, so a machine that isn't shows no list. */
	let connected = $derived(workspace.machines.some((place) => place.machine.id !== null));
	/** One per machine: a machine can hold several workspaces for the same repository. */
	let machines = $derived(
		workspace.machines.filter(
			(place, index, all) =>
				all.findIndex((other) => other.machine.id === place.machine.id) === index
		)
	);
	let names = $derived(machines.map(machineName).join(', '));
	/** The machines that share this very workspace. */
	let sharing = $derived(
		new Set(workspace.machines.filter((p) => p.relation === 'shared').map((p) => p.machine.id))
	);
	/** Its key: another machine's names the machine, so it opens that copy. */
	let key = $derived(keyFor(workspace));
	let sessions = $derived(workspace.sessions ?? []);
	let shared = $derived(sharedWith(workspace.shared_with));

	/** The key that opens a row's workspace: this machine's, or the machine's copy's. */
	function placeKey(place: MachinePlace): string {
		return workspaceKey(place.workspace, place.this ? null : place.machine.id);
	}

	function machineName(place: MachinePlace): string {
		return place.machine.name ?? 'Unnamed machine';
	}
</script>

<article class="card">
	<div class="name">
		<h2>
			<a href={resolve('/w/[workspace]', { workspace: key })}>{workspace.name}</a>
		</h2>
		{#if workspace.read_only && workspace.machine}
			<span class="owner">
				<span class="badge">Read-only</span>
				{workspace.machine.name}'s workspace
			</span>
		{:else if labelled}
			<span class="owner">This machine</span>
		{/if}
		{#if shared}<span class="shared">{shared}</span>{/if}
		{#if workspace.location}
			<span class="path" title={workspace.location.path}>
				<span class="visually-hidden">{kindLabel(workspace.location)}</span>
				{workspace.location.path}
			</span>
		{:else}
			<span class="path none" title={NO_LOCATION_WHY}>{NO_LOCATION}</span>
		{/if}
		{#if sessions.length > 0}
			<span class={['sessions', { named: shared }]}>
				<span class="visually-hidden">Open sessions:</span>
				{#each sessions as open, index (`${open.machine?.id}/${open.name}`)}
					{#if index > 0},{/if}
					<span class="session">
						<SessionLink workspace={key} session={open.name} />
						<span class="harness">{harnessName(open.harness)}</span><OnMachine
							machine={elsewhere(open.machine, workspace.machine)}
						/>
					</span>
				{/each}
			</span>
		{/if}
		{#if connected && workspace.machines.length === 1}
			<span class="on">On {machineName(workspace.machines[0])} only</span>
		{:else if connected}
			<button
				type="button"
				class="on toggle"
				aria-expanded={open}
				aria-controls={listId}
				onclick={() => (open = !open)}
			>
				<span class="count">
					On {machines.length}
					{machines.length === 1 ? 'machine' : 'machines'}
				</span>
				<span class="names">{names}</span>
				<span class="chev"><Icon name="chevronDown" /></span>
			</button>
		{/if}
	</div>
	<dl class="metrics">
		<div class="metric">
			<dt>Last activity</dt>
			<dd>
				{#if workspace.last_activity_at}
					<RelativeTime iso={workspace.last_activity_at} />
				{:else}
					<span class="zero">None yet</span>
				{/if}
			</dd>
		</div>
		<div class="metric">
			<dt>Open sessions</dt>
			<dd class={{ zero: workspace.open_sessions === 0 }}>{workspace.open_sessions}</dd>
		</div>
		<div class="metric">
			<dt>Waiting on you</dt>
			{#if workspace.waiting_on_human > 0}
				<dd class="you"><StatusGlyph state="you" />{workspace.waiting_on_human}</dd>
			{:else}
				<dd class="zero">0</dd>
			{/if}
		</div>
	</dl>
	<div class="copy">
		<CopyLink
			compact
			label={`Copy link to ${workspace.name}`}
			target={{ kind: 'workspace', workspace: key }}
		/>
	</div>
	<!-- After the metrics and Copy link, in reading order: the toggle above
	     comes before Copy link, and the list it opens after it. -->
	{#if connected && workspace.machines.length > 1}
		<ul class="places" id={listId} hidden={!open} aria-label={`Machines ${workspace.name} is on`}>
			{#each workspace.machines as place (`${place.machine.id}/${place.workspace}/${place.relation}`)}
				<li class="place">
					<span class="machine">
						{#if place.home || place.relation === 'shared'}
							<span class="machine-name" title={machineName(place)}>{machineName(place)}</span>
						{:else}
							<a
								class="machine-name"
								href={resolve('/w/[workspace]', { workspace: placeKey(place) })}
								title={machineName(place)}
							>
								{machineName(place)}
							</a>
						{/if}
						{#if place.this}
							<span class="this">This machine</span>
						{/if}
					</span>
					<span class="status">
						{#if place.status === 'live'}
							Live
						{:else if place.status === 'seen' && place.last_seen}
							Seen <RelativeTime iso={place.last_seen} />
						{:else if place.status === 'never_connected'}
							Never connected
						{/if}
					</span>
					<span class="where">
						{#if place.location}
							<span class="path" title={place.location.path}>
								<span class="visually-hidden">{kindLabel(place.location)}</span>
								{place.location.path}
							</span>
						{:else if place.relation === 'shared'}
							<span class="none">Shares this workspace</span>
						{:else}
							<span class="none">Not received yet</span>
						{/if}
						{#if sharing.has(place.machine.id) && place.relation === 'same_repository'}
							<!-- That machine shares this one and holds another for the same repository. -->
							<span class="as">Its own workspace</span>
						{/if}
						{#if place.workspace !== workspace.name}
							<span class="as">as {place.workspace}</span>
						{/if}
					</span>
				</li>
			{/each}
		</ul>
	{/if}
</article>

<style>
	/* One row while the name keeps room beside the metrics; then the metrics
	   go under the name and path; at a phone's width they stack as label and
	   value rows (FR-011). The machines' list, when open, takes the card's
	   full width under them. The column the cards sit in is their container. */
	.card {
		position: relative;
		display: grid;
		grid-template-columns: minmax(0, 1fr) auto var(--control);
		grid-template-areas:
			'name metrics copy'
			'places places places';
		column-gap: var(--space-4);
		align-items: start;
		padding: var(--space-4) var(--space-5);
		border: 1px solid var(--line);
		border-radius: var(--radius-card);
	}
	.card:hover {
		border-color: var(--line-2);
	}
	.name {
		grid-area: name;
		display: flex;
		flex-direction: column;
		gap: var(--space-1);
		min-width: 0;
	}
	h2 {
		margin: 0;
		font: var(--type-card);
	}
	h2 a {
		text-decoration: none;
	}
	/* The whole card opens the workspace; Copy link, the machines' toggle,
	   and their list sit above that layer. */
	h2 a::after {
		content: '';
		position: absolute;
		inset: 0;
		border-radius: var(--radius-card);
	}
	h2 a:focus-visible {
		outline: none;
	}
	h2 a:focus-visible::after {
		outline: 2px solid var(--accent);
		outline-offset: 2px;
	}
	.path {
		font: var(--type-id);
		color: var(--text-3);
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.none {
		font: var(--type-meta);
		color: var(--text-3);
	}
	.owner,
	.sessions {
		font: var(--type-meta);
		color: var(--text-2);
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	/* A shared workspace's sessions wrap, so each keeps its machine in view. */
	.sessions.named {
		white-space: normal;
		overflow-wrap: anywhere;
	}
	/* Every machine it's shared with is named, on as many lines as that takes. */
	.shared {
		font: var(--type-meta);
		color: var(--text-2);
		overflow-wrap: anywhere;
		text-wrap: pretty;
	}
	.badge {
		margin-right: var(--space-1);
		padding: 0 var(--space-2);
		border: 1px solid var(--accent-line);
		border-radius: 999px;
		color: var(--accent);
	}
	.harness {
		color: var(--text-3);
	}
	/* A session's link sits above the layer that opens the workspace, as the
	   machines' toggle does (FR-023). */
	.session :global(.session-link) {
		position: relative;
		z-index: 1;
	}
	.on {
		font: var(--type-meta);
		color: var(--text-3);
	}
	/* The toggle reads as a line of the card, its text starting under the
	   path's and its chevron after the names. */
	.toggle {
		position: relative;
		z-index: 1;
		display: flex;
		align-items: center;
		gap: var(--space-1);
		max-width: 100%;
		padding: 0;
		border: 0;
		background: none;
		color: var(--text-2);
		text-align: left;
		cursor: pointer;
	}
	.toggle:hover {
		color: var(--text);
	}
	.chev {
		display: flex;
		flex: none;
		color: var(--text-3);
		transition: transform var(--fast) var(--ease-out);
	}
	.toggle[aria-expanded='true'] .chev {
		transform: rotate(180deg);
	}
	.count {
		flex: none;
	}
	.names {
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
		color: var(--text-3);
	}
	.names::before {
		content: '· ';
	}
	@media (prefers-reduced-motion: reduce) {
		.chev {
			transition: none;
		}
	}
	.places {
		grid-area: places;
		position: relative;
		z-index: 1;
		margin: var(--space-4) 0 0;
		padding: var(--space-3) 0 0;
		border-top: 1px solid var(--line);
		list-style: none;
	}
	.places[hidden] {
		display: none;
	}
	/* One template for every row, so the machine, status, and path columns
	   line up down the list. */
	.place {
		display: grid;
		grid-template-columns: 160px 128px minmax(0, 1fr);
		column-gap: var(--space-4);
		align-items: baseline;
		padding: var(--space-1) 0;
		font: var(--type-meta);
	}
	.machine {
		display: flex;
		align-items: baseline;
		gap: var(--space-2);
		min-width: 0;
	}
	.machine-name {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
		color: var(--text);
		font-weight: 500;
	}
	a.machine-name {
		text-decoration: none;
	}
	a.machine-name:hover {
		text-decoration: underline;
	}
	.this {
		flex: none;
		color: var(--text-3);
	}
	.status {
		color: var(--text-2);
		white-space: nowrap;
	}
	.where {
		display: flex;
		align-items: baseline;
		gap: var(--space-2);
		min-width: 0;
	}
	.as {
		flex: none;
		color: var(--text-3);
	}
	.metrics {
		grid-area: metrics;
		margin: 0;
		display: grid;
		grid-template-columns: repeat(3, 112px);
		column-gap: var(--space-4);
	}
	.metric {
		display: flex;
		flex-direction: column;
		gap: var(--space-1);
	}
	dt {
		font: var(--type-meta);
		color: var(--text-3);
	}
	dd {
		margin: 0;
		display: flex;
		align-items: center;
		gap: 6px;
		font-weight: 500;
	}
	dd.you {
		color: var(--accent);
	}
	.zero {
		color: var(--text-3);
		font-weight: 400;
	}
	.copy {
		grid-area: copy;
		position: relative;
		z-index: 1;
		margin-top: -2px;
	}
	@container cards (max-width: 679.98px) {
		.card {
			grid-template-columns: minmax(0, 1fr) var(--control);
			grid-template-areas:
				'name copy'
				'metrics metrics'
				'places places';
			row-gap: var(--space-4);
		}
		.metrics {
			grid-template-columns: repeat(3, minmax(0, 1fr));
		}
		.places {
			margin-top: 0;
		}
	}
	/* With less room than three columns need for a path to read, a row
	   stacks: its machine and status on one line, the path under them. */
	@container cards (max-width: 639.98px) {
		.place {
			grid-template-columns: minmax(0, 1fr) auto;
			grid-template-areas:
				'machine status'
				'where where';
			row-gap: var(--space-1);
			padding: var(--space-2) 0;
		}
		.machine {
			grid-area: machine;
		}
		.status {
			grid-area: status;
		}
		.where {
			grid-area: where;
		}
	}
	@container cards (max-width: 399.98px) {
		.metrics {
			grid-template-columns: minmax(0, 1fr);
			row-gap: var(--space-2);
		}
		.metric {
			flex-direction: row;
			justify-content: space-between;
			align-items: baseline;
		}
	}
</style>
