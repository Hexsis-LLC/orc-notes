<script lang="ts">
	import SessionLink from '$lib/components/SessionLink.svelte';
	import { resolve } from '$lib/nav/route';
	import { page } from '$app/state';
	import { api, live } from '$lib/api';
	import '$lib/components/entry/entry-page.css';
	import EntryNotes from '$lib/components/entry/EntryNotes.svelte';
	import { NOT_FINAL_WHY, notFinal } from '$lib/components/entry/final';
	import { glyphFor } from '$lib/components/entries/state';
	import OnMachine from '$lib/components/OnMachine.svelte';
	import StatusGlyph from '$lib/components/StatusGlyph.svelte';
	import { getWorkspace } from '$lib/components/workspace/context';
	import { otherMachine } from '$lib/components/workspace/machines';
	import RelativeTime from '$lib/format/RelativeTime.svelte';
	import { workspaceCrumb } from '$lib/nav/lineage';
	import { setCrumbs, setCurrentTarget } from '$lib/nav/current.svelte';

	const context = getWorkspace();
	let workspace = $derived(page.params.workspace ?? '');
	let entry = $derived(page.params.entry ?? '');
	let raw = $derived(page.params.n ?? '');
	let n = $derived(Number(raw));
	/** Only a whole version number from 1 up names a version. */
	let valid = $derived(isVersion(raw));

	function isVersion(text: string): boolean {
		return /^[1-9][0-9]*$/.test(text);
	}

	// The entry as it was at version n, with its human note then (FR-014, FR-024).
	const data = live(
		async () => {
			const ws = page.params.workspace ?? '';
			const id = page.params.entry ?? '';
			if (!isVersion(page.params.n ?? '')) return null;
			const version = Number(page.params.n);
			const [v, note, history] = await Promise.all([
				api.version(ws, id, version),
				api.humanNote(ws, id, version),
				api.history(ws, id)
			]);
			return { version: v.version, note: note.human_note, total: history.versions.length };
		},
		{ key: () => `${page.params.workspace}/${page.params.entry}/${page.params.n}` }
	);

	setCurrentTarget(() => (valid ? { kind: 'version', workspace, entry, version: n } : null));
	setCrumbs(() => [
		workspaceCrumb(workspace),
		{ id: entry, label: '', href: resolve('/w/[workspace]/entry/[entry]', { workspace, entry }) },
		{ label: valid ? `v${n}` : raw }
	]);

	let snapshot = $derived(data.value?.version.snapshot);
	let harness = $derived(
		context?.value?.sessions.find((s) => s.name === data.value?.version.session)?.harness ?? null
	);
	/** The other machine its session runs on, in a shared workspace (sync-service FR-042). */
	let machine = $derived(otherMachine(context?.value, data.value?.version.session ?? ''));
</script>

{#if !valid}
	<p class="entry-page">No version {raw} of {entry}.</p>
{:else if data.error && !data.value}
	<p class="entry-page">Couldn't open version {n} of {entry}: {data.error.message}</p>
{:else if data.value && snapshot}
	{@const v = data.value.version}
	<div class="entry-page">
		<header class="page-head">
			<h1><span class="id">{entry}</span>{String(snapshot.title)}</h1>
			<div class="facts">
				<span>Version {v.version} of {data.value.total}</span>
				<span>
					<StatusGlyph
						state={glyphFor({
							needs_human: Boolean(snapshot.needs_human),
							status_group: snapshot.status_group as 'todo'
						})}
					/>{String(snapshot.status)}
				</span>
				<span>{String(snapshot.workflow)}</span>
				<span>
					<span>
						<SessionLink {workspace} session={v.session} /><OnMachine {machine} /> · <RelativeTime
							iso={v.written_at}
						/>
					</span>
				</span>
				{#if snapshot.deleted}<span>Deleted</span>{/if}
			</div>
			{#if notFinal(context?.value, v)}
				<p class="unsettled">Not final: {NOT_FINAL_WHY}</p>
			{/if}
			<nav class="nav" aria-label="Versions">
				{#if v.version > 1}
					<a
						href={resolve('/w/[workspace]/entry/[entry]/version/[n]', {
							workspace,
							entry,
							n: String(v.version - 1)
						})}
					>
						Previous version
					</a>
					<a
						href={resolve('/w/[workspace]/entry/[entry]/compare/[range]', {
							workspace,
							entry,
							range: `${v.version - 1}..${v.version}`
						})}
					>
						Compare with v{v.version - 1}
					</a>
				{/if}
				{#if v.version < data.value.total}
					<a
						href={resolve('/w/[workspace]/entry/[entry]/version/[n]', {
							workspace,
							entry,
							n: String(v.version + 1)
						})}
					>
						Next version
					</a>
				{/if}
				<a href={resolve('/w/[workspace]/entry/[entry]', { workspace, entry })}>Current entry</a>
			</nav>
		</header>
		<EntryNotes
			note={data.value.note}
			body={String(snapshot.body ?? '')}
			{workspace}
			{entry}
			session={v.session}
			{harness}
			{machine}
		/>
	</div>
{/if}

<style>
	.unsettled {
		margin: 0;
		color: var(--text-2);
		text-wrap: pretty;
	}
</style>
