<!--
	A session's Overview tab (session-overview-harness FR-016 to FR-025): its
	harness and every move between harnesses, its basics, its work, its
	context check, and the instructions that apply to it by layer with the
	pending ones marked. Read-only and live; its only controls are links and
	Copy link, which copies the session's reference. Built to the approved
	prototype in docs/design/prototypes/session-overview/.
-->
<script lang="ts">
	import { page } from '$app/state';
	import { api, live, type OverviewInstruction, type ReferenceTarget } from '$lib/api';
	import Icon from '$lib/components/Icon.svelte';
	import { getWorkspace } from '$lib/components/workspace/context';
	import { otherMachine } from '$lib/components/workspace/machines';
	import { logPath } from '$lib/components/workspace/views';
	import { cadenceLabel } from '$lib/format/cadence';
	import { harnessName } from '$lib/format/harness.svelte';
	import RelativeTime from '$lib/format/RelativeTime.svelte';
	import { exactTime } from '$lib/format/time';
	import { setCurrentTarget } from '$lib/nav/current.svelte';
	import { filterToSearch } from '$lib/nav/filter';
	import { resolve } from '$lib/nav/route';

	let workspace = $derived(page.params.workspace ?? '');
	let session = $derived(page.params.session ?? '');
	const context = getWorkspace();
	/** The other machine it runs on, in a shared workspace (sync-service FR-042). */
	let otherMachineName = $derived(otherMachine(context?.value, session));

	const overview = live(
		() => api.sessionOverview(page.params.workspace ?? '', page.params.session ?? ''),
		{ key: () => `${page.params.workspace}|${page.params.session}` }
	);

	setCurrentTarget((): ReferenceTarget => ({ kind: 'session', workspace, session }));

	let data = $derived(overview.value);
	/** The machine it runs on, by name; "This machine" before this one connects. */
	let machineName = $derived(
		data?.held_on?.machine.name ?? data?.session.machine?.name ?? 'This machine'
	);

	let groups = $derived(
		data
			? [
					{ label: 'Global', instructions: data.instructions.global },
					{
						label: `Harness · ${harnessName(data.session.harness)}`,
						instructions: data.instructions.harness
					},
					{ label: `Machine · ${machineName}`, instructions: data.instructions.machine },
					{ label: 'Workspace', instructions: data.instructions.workspace }
				]
			: []
	);
	let applying = $derived(groups.reduce((n, group) => n + group.instructions.length, 0));
	let pendingCount = $derived(
		groups.reduce((n, group) => n + group.instructions.filter((i) => i.pending).length, 0)
	);

	let listPath = $derived(resolve('/w/[workspace]/list', { workspace }));
	let mapPath = $derived(resolve('/w/[workspace]/map/session/[session]', { workspace, session }));

	/**
	 * Where an instruction shows on its Instructions screen (FR-020): a
	 * workspace one by its ID, any other by its owning machine and ID, as an
	 * instruction reference opens it. IDs and machine IDs need no escaping.
	 */
	function instructionHref(instruction: OverviewInstruction): string {
		if (instruction.layer === 'workspace') {
			return `${resolve('/w/[workspace]/instructions', { workspace })}?focus=${instruction.id}`;
		}
		const focus = instruction.owner ? `${instruction.owner.id}:${instruction.id}` : instruction.id;
		return `${resolve('/instructions')}?focus=${focus}`;
	}

	const moments = { start: 'Due at start', write: 'Due at a write', close: 'Due at close' };

	/** "1 entry" or "3 entries". */
	const counted = (n: number, one: string, many: string) => `${n} ${n === 1 ? one : many}`;
	const minutes = (secs: number) => Math.ceil(secs / 60);
</script>

<div class="ov">
	<div class="ovh">
		<h2>{session} overview</h2>
		{#if data}
			<span class="n">
				{data.session.state === 'open'
					? 'Open'
					: 'Closed'}{#if data.session.last_activity_at}&nbsp;· active <RelativeTime
						iso={data.session.last_activity_at}
					/>{/if}
			</span>
		{/if}
	</div>
	{#if overview.error && !data}
		<p class="empty">Couldn't read the session: {overview.error.message}</p>
	{:else if data}
		{#if overview.error}
			<p class="stale">
				Couldn't read the latest: {overview.error.message} Showing what was read before.
			</p>
		{/if}
		<!-- Each href is resolved above; the search adds only its filters. -->
		<!-- eslint-disable svelte/no-navigation-without-resolve -->
		<div class="grid">
			<section class="sec harness" aria-labelledby="ov-harness">
				<h3 id="ov-harness">Harness</h3>
				<p class="now">
					<span class="hname">{harnessName(data.session.harness)}</span><span class="hid">
						{data.session.harness}
					</span>
				</p>
				{#if data.moves.length === 0}
					<p class="quiet">Always ran in {harnessName(data.session.harness)}</p>
				{:else}
					<p class="quiet">Since <RelativeTime iso={data.moves[0].at} /></p>
					<h4 class="sub" id="ov-moves">Moves</h4>
					<!-- Without bullets, WebKit drops a list's role unless it is set. -->
					<ol class="moves" role="list" aria-labelledby="ov-moves">
						{#each data.moves as move, i (i)}
							<li>
								<span class="when"><RelativeTime iso={move.at} /></span>
								<span class="move">
									From <b>{harnessName(move.from)}</b> to <b>{harnessName(move.to)}</b>
								</span>
							</li>
						{/each}
						<li>
							<span class="when"><RelativeTime iso={data.session.created_at} /></span>
							<span class="move">Started in <b>{harnessName(data.started_in)}</b></span>
						</li>
					</ol>
				{/if}
			</section>

			<section class="sec basics" aria-labelledby="ov-basics">
				<h3 id="ov-basics">Basics</h3>
				<dl>
					<dt>Machine</dt>
					<dd>
						{#if data.held_on}{machineName}
							<span class="note">
								Read-only
							</span>{:else if data.session.machine && !otherMachineName}{machineName}
							<span class="note">This machine</span>{:else}{machineName}{/if}
					</dd>
					<dt>State</dt>
					<dd>{data.session.state === 'open' ? 'Open' : 'Closed'}</dd>
					<dt>Started</dt>
					<dd>
						<RelativeTime iso={data.session.created_at} />
						<span class="note">{exactTime(data.session.created_at)}</span>
					</dd>
					<dt>Last activity</dt>
					<dd>
						{#if data.session.last_activity_at}<RelativeTime
								iso={data.session.last_activity_at}
							/>{:else}<span class="quiet">None yet</span>{/if}
					</dd>
					<dt>Closed</dt>
					<dd class={{ quiet: !data.session.closed_at }}>
						{#if data.session.closed_at}<RelativeTime iso={data.session.closed_at} />{:else}Not
							closed{/if}
					</dd>
				</dl>
			</section>

			<section class="sec work" aria-labelledby="ov-work">
				<h3 id="ov-work">Its work</h3>
				<div class="metrics">
					<a
						class={['metric', { zero: data.session.unfinished_count === 0 }]}
						href={listPath + filterToSearch({ session })}
						aria-label="Unfinished: {counted(data.session.unfinished_count, 'entry', 'entries')}"
					>
						<span class="mlabel">Unfinished</span>
						<span class="mvalue">{data.session.unfinished_count}</span>
					</a>
					<a
						class={['metric', 'you', { zero: data.waiting_count === 0 }]}
						href={listPath + filterToSearch({ session, needs_human: true })}
						aria-label="Waiting on you: {counted(data.waiting_count, 'entry', 'entries')}"
					>
						<span class="mlabel">Waiting on you</span>
						<span class="mvalue">
							{#if data.waiting_count > 0}<svg
									class="you-mark"
									viewBox="0 0 16 16"
									width="16"
									height="16"
									fill="none"
									stroke="currentColor"
									stroke-width="1.5"
									aria-hidden="true"
								>
									<circle cx="8" cy="8" r="5.25" /><circle
										cx="8"
										cy="8"
										r="2.4"
										fill="currentColor"
										stroke="none"
									/>
								</svg>{/if}{data.waiting_count}
						</span>
					</a>
					<a
						class={['metric', { zero: data.session.fog_count === 0 }]}
						href={mapPath}
						aria-label="Open fog: {counted(data.session.fog_count, 'item', 'items')}"
					>
						<span class="mlabel">Open fog</span>
						<span class="mvalue">{data.session.fog_count}</span>
					</a>
				</div>
				<p class="links">
					<a class="lbtn" href={mapPath}><Icon name="map" /><span>Session map</span></a>
					<a class="lbtn" href={logPath(workspace, session)}><Icon name="log" /><span>Log</span></a>
				</p>
			</section>

			<section class="sec check" aria-labelledby="ov-check">
				<h3 id="ov-check">Context check</h3>
				{#if data.check.state === 'due'}
					<p class="cstate">
						<b>Due.</b> Its next write is held until it answers <code>orcnotes session check</code>.
					</p>
					<p class="cdetail">
						{data.check.writes_since} of {data.check.every} writes and {Math.floor(
							data.check.active_secs / 60
						)} of {minutes(data.check.after_secs)} min of writing since its last resume.
					</p>
				{:else if data.check.state === 'not_due'}
					<p class="cstate">
						<b>Not due.</b>
						{counted(data.check.writes_left, 'write', 'writes')} or {minutes(
							data.check.active_secs_left
						)} min of writing left.
					</p>
					<p class="cdetail">
						{data.check.writes_since} of {data.check.every} writes and {Math.floor(
							data.check.active_secs / 60
						)} of {minutes(data.check.after_secs)} min of writing since its last resume.
					</p>
				{:else if data.check.state === 'closed'}
					<p class="cstate quiet">A closed session's context check doesn't run.</p>
				{:else}
					<p class="cstate quiet">Known only on {machineName}.</p>
				{/if}
			</section>

			<section class="sec instr" aria-labelledby="ov-instr">
				<h3>
					<span id="ov-instr">Instructions</span><span class="hmeta">
						{applying} apply · {pendingCount} pending
					</span>
				</h3>
				{#each groups as group (group.label)}
					<section class="group" aria-label="{group.label} instructions">
						<h4>{group.label}<span>{group.instructions.length}</span></h4>
						{#if group.instructions.length === 0}
							<p class="none">None apply to this session.</p>
						{:else}
							<ul role="list">
								{#each group.instructions as instruction (instruction.id)}
									<li>
										<a class="irow" href={instructionHref(instruction)}>
											<span class="iid">{instruction.id}</span>
											<span class="itext">{instruction.text}</span>
											<span class="icad">
												<code>{instruction.cadence}</code><span>
													{cadenceLabel(instruction.cadence)}
												</span>
											</span>
											<span class="ipend">
												{#if instruction.pending}
													<span class="pending">Pending</span>
													<span class="due">
														{moments[instruction.pending.moment]}, <RelativeTime
															iso={instruction.pending.due_at}
														/>
													</span>
												{/if}
											</span>
										</a>
									</li>
								{/each}
							</ul>
						{/if}
					</section>
				{/each}
			</section>
		</div>
		<!-- eslint-enable svelte/no-navigation-without-resolve -->
	{/if}
</div>

<style>
	.ov {
		flex: 1;
		min-height: 0;
		overflow: auto;
		padding-bottom: var(--space-6);
		container: overview / inline-size;
	}
	.ovh {
		display: flex;
		align-items: baseline;
		gap: var(--space-3);
		padding: var(--space-4) var(--gutter) var(--space-3);
		border-bottom: 1px solid var(--line);
	}
	h2 {
		margin: 0;
		font: 600 15px/24px var(--font-ui);
	}
	.n {
		font: var(--type-meta);
		color: var(--text-3);
	}
	.grid {
		display: grid;
		grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
	}
	.sec {
		min-width: 0;
		padding: var(--space-4) var(--gutter) var(--space-5);
		border-bottom: 1px solid var(--line);
	}
	.harness,
	.work {
		border-right: 1px solid var(--line);
	}
	.instr {
		grid-column: 1 / -1;
		padding: var(--space-4) 0 0;
		border-bottom: 0;
	}
	h3 {
		margin: 0 0 var(--space-3);
		display: flex;
		align-items: baseline;
		gap: var(--space-3);
		font: 600 13px/20px var(--font-ui);
	}
	.instr h3 {
		padding: 0 var(--gutter);
	}
	.hmeta {
		font: var(--type-meta);
		color: var(--text-3);
	}
	.now {
		margin: 0;
		display: flex;
		flex-wrap: wrap;
		align-items: baseline;
		gap: var(--space-2);
	}
	.hname {
		font: var(--type-card);
	}
	.hid {
		font: var(--type-id);
		color: var(--text-3);
	}
	.quiet {
		color: var(--text-3);
	}
	.harness .quiet {
		margin: 2px 0 0;
		font: var(--type-meta);
	}
	.sub {
		margin: var(--space-4) 0 0;
		font: var(--type-meta);
		color: var(--text-3);
	}
	.moves {
		list-style: none;
		margin: var(--space-1) 0 0;
		padding: 0;
	}
	.moves li {
		display: grid;
		grid-template-columns: 96px minmax(0, 1fr);
		column-gap: var(--space-4);
		align-items: baseline;
		padding: 6px 0;
		border-bottom: 1px solid var(--line);
	}
	.moves li:last-child {
		border-bottom: 0;
	}
	.when {
		font: var(--type-meta);
		line-height: 20px;
		color: var(--text-3);
	}
	.move b {
		font-weight: 500;
	}
	dl {
		margin: 0;
		display: grid;
		grid-template-columns: 112px minmax(0, 1fr);
		row-gap: var(--space-2);
		column-gap: var(--space-4);
	}
	dt {
		font: var(--type-meta);
		line-height: 20px;
		color: var(--text-3);
	}
	dd {
		min-width: 0;
		margin: 0;
	}
	.note {
		font: var(--type-meta);
		color: var(--text-3);
	}
	.metrics {
		display: grid;
		grid-template-columns: repeat(3, 112px);
		column-gap: var(--space-4);
	}
	.metric {
		display: flex;
		flex-direction: column;
		gap: var(--space-1);
		margin: -6px calc(-1 * var(--space-2));
		padding: 6px var(--space-2);
		border-radius: var(--radius-control);
		color: var(--text);
		text-decoration: none;
	}
	.metric:hover {
		background: var(--hover);
	}
	.mlabel {
		font: var(--type-meta);
		color: var(--text-3);
	}
	.mvalue {
		display: flex;
		align-items: center;
		gap: 6px;
		font-size: 15px;
		font-weight: 500;
		line-height: 20px;
	}
	.metric.you .mvalue {
		color: var(--accent);
	}
	.metric.zero .mvalue {
		color: var(--text-3);
		font-weight: 400;
	}
	.links {
		margin: var(--space-4) 0 0;
		display: flex;
		flex-wrap: wrap;
		gap: var(--space-2);
	}
	.lbtn {
		height: var(--control);
		display: inline-flex;
		align-items: center;
		gap: 6px;
		padding: 0 var(--space-2);
		border: 1px solid var(--line);
		border-radius: var(--radius-control);
		color: var(--text-2);
		text-decoration: none;
	}
	.lbtn:hover {
		border-color: var(--line-2);
		color: var(--text);
	}
	.lbtn :global(.icon) {
		color: var(--text-3);
	}
	.cstate {
		max-width: 72ch;
		margin: 0;
	}
	.cstate b {
		font-weight: 600;
	}
	code {
		font: 400 12px/20px var(--font-mono);
	}
	.cdetail {
		margin: 2px 0 0;
		font: var(--type-meta);
		color: var(--text-3);
	}
	.group {
		border-top: 1px solid var(--line);
	}
	.group h4 {
		margin: 0;
		display: flex;
		gap: var(--space-2);
		padding: var(--space-3) var(--gutter) var(--space-1);
		font: 600 12px/16px var(--font-ui);
		color: var(--text-2);
	}
	.group h4 span {
		font-weight: 400;
		color: var(--text-3);
	}
	ul {
		list-style: none;
		margin: 0;
		padding: 0;
	}
	.none {
		margin: 0;
		padding: var(--space-1) var(--gutter) var(--space-3);
		color: var(--text-3);
	}
	.irow {
		display: grid;
		grid-template-columns: 48px minmax(0, 1fr) 168px 136px;
		column-gap: var(--space-4);
		align-items: start;
		padding: 10px var(--gutter);
		border-bottom: 1px solid var(--line);
		color: var(--text);
		text-decoration: none;
	}
	li:last-child .irow {
		border-bottom: 0;
	}
	.irow:hover {
		background: var(--hover);
	}
	.iid {
		font: var(--type-id);
		line-height: 20px;
		color: var(--text-3);
	}
	.itext {
		max-width: 96ch;
		text-wrap: pretty;
	}
	.icad {
		display: flex;
		flex-direction: column;
	}
	.icad span,
	.due {
		font: var(--type-meta);
		color: var(--text-3);
	}
	.ipend {
		display: flex;
		flex-direction: column;
		align-items: flex-start;
		gap: 2px;
	}
	.pending {
		display: inline-flex;
		align-items: center;
		height: 20px;
		padding: 0 6px;
		border: 1px solid var(--line-2);
		border-radius: var(--radius-control);
		font: 500 12px/16px var(--font-ui);
		color: var(--text);
	}
	.empty {
		margin: var(--space-5) var(--gutter);
		color: var(--text-2);
	}
	.stale {
		margin: var(--space-3) var(--gutter) 0;
		color: var(--text-2);
	}
	/* One column: the groups keep their order. */
	@container overview (max-width: 759.98px) {
		.grid {
			grid-template-columns: minmax(0, 1fr);
		}
		.harness,
		.work {
			border-right: 0;
		}
	}
	@container overview (max-width: 559.98px) {
		.irow {
			grid-template-columns: 48px minmax(0, 1fr);
			grid-template-areas: 'id text' '. cad' '. pend';
			row-gap: var(--space-1);
		}
		.iid {
			grid-area: id;
		}
		.itext {
			grid-area: text;
		}
		.icad {
			grid-area: cad;
			flex-direction: row;
			align-items: baseline;
			gap: var(--space-2);
		}
		.ipend {
			grid-area: pend;
			flex-direction: row;
			align-items: baseline;
			gap: var(--space-2);
		}
		.ipend:empty {
			display: none;
		}
		.metrics {
			grid-template-columns: repeat(3, minmax(0, 1fr));
		}
		dl {
			grid-template-columns: 96px minmax(0, 1fr);
		}
		.moves li {
			grid-template-columns: 80px minmax(0, 1fr);
		}
	}
</style>
