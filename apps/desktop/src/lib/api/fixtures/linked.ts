// The dev fixtures' shared workspace (sync-service FR-064): this machine's
// orc-notes with Omarchy's part, and, asked for three, Build box's, whose
// copy stopped three days ago and whose work workflow has a status only it
// has. Each part holds its own e4 and e30, as machines repeat short IDs.
// Omarchy's e32 is merged into this machine's e4, and Build box's e5 was too,
// but changed since, so it's listed again.
// `?linked=2` or `?linked=3` turns it on; without it nothing here shows.
import type {
	EntryDetail,
	EntrySummary,
	FogItem,
	MachineRef,
	MapResult,
	Marks,
	Merge,
	Part,
	Session,
	WorkspaceCard
} from '../types';
import {
	buildBoxMachine,
	entry,
	minutesAgo,
	omarchyMachine,
	sessions,
	thisMachine,
	v,
	workflows,
	workspaces,
	type FixtureEntry
} from './data';

const SHARED = 'orc-notes';
const THREE_DAYS = 3 * 24 * 60;

const note = (what: string, options: string) => `## What this is
${what}

## What I need from you
A pick of one.

## Why it needs you
It decides what every release is checked on.

## Options
${options}

## My recommendation
The first.

## How to answer
Say which in the chat.
`;

/** A session of another machine's part. */
const session = (name: string, harness: string, active: number, unfinished: number): Session => ({
	name,
	harness,
	state: 'open',
	created_at: minutesAgo(active + 600),
	last_activity_at: minutesAgo(active),
	closed_at: null,
	unfinished_count: unfinished,
	fog_count: 1
});

const openFog = (id: string, title: string, on: string | null, minutes: number): FogItem => ({
	id,
	title,
	session: 'orchestrator',
	entry: on,
	created_at: minutesAgo(minutes),
	updated_at: minutesAgo(minutes),
	resolution: null,
	resolved_at: null,
	reason: null,
	promoted_entry: null
});

/** The status only Build box's work workflow has. */
const queued = { name: 'queued', group: 'waiting' as const, needs_human: false };
export const linkedWorkflows = workflows.map((workflow) =>
	workflow.name === 'work' ? { ...workflow, statuses: [...workflow.statuses, queued] } : workflow
);

type Held = { machine: MachineRef; entries: FixtureEntry[]; sessions: Session[]; fog: FogItem[] };

const omarchyPart: Held = {
	machine: omarchyMachine,
	sessions: [session('orchestrator', 'pi', 9, 4)],
	fog: [
		openFog('f1', 'Does every Wayland bar show a tray icon?', null, 90),
		openFog('f2', 'Is the icon cache rebuilt on upgrade?', 'e4', 60)
	],
	entries: [
		entry({
			id: 'e4',
			title: 'Package Orc Notes for the AUR',
			workflow: 'work',
			status: 'doing',
			created_at: minutesAgo(300),
			versions: [
				v(300, ['created'], 'Ship a PKGBUILD.', 'todo', 'Package Orc Notes for the AUR'),
				v(35, ['status'], 'Ship a PKGBUILD.', 'doing', 'Package Orc Notes for the AUR')
			]
		}),
		entry({
			id: 'e9',
			title: 'Check the PKGBUILD in a clean chroot',
			workflow: 'work',
			status: 'todo',
			parent: 'e4',
			created_at: minutesAgo(280),
			versions: [v(280, ['created'], 'Build it.', 'todo', 'Check the PKGBUILD in a clean chroot')]
		}),
		entry({
			id: 'e30',
			title: 'Which Linux desktops do we test on?',
			workflow: 'question',
			status: 'asked',
			created_at: minutesAgo(9),
			versions: [
				v(
					9,
					['created'],
					'Pick the desktops each release is checked on.',
					'asked',
					'Which Linux desktops do we test on?',
					note('A list of desktops to test on.', '1. Hyprland and GNOME.\n2. GNOME alone.')
				)
			]
		}),
		entry({
			id: 'e31',
			title: 'Write the desktop test plan',
			workflow: 'work',
			status: 'todo',
			blocked_by: ['e30'],
			related_to: ['e32'],
			created_at: minutesAgo(8),
			versions: [v(8, ['created'], 'One page.', 'todo', 'Write the desktop test plan')]
		}),
		entry({
			id: 'e32',
			title: 'Build the desktop app',
			workflow: 'work',
			status: 'todo',
			created_at: minutesAgo(200),
			versions: [v(200, ['created'], 'The same app.', 'todo', 'Build the desktop app')]
		})
	]
};

const buildBoxPart: Held = {
	machine: buildBoxMachine,
	sessions: [session('orchestrator', 'codex', THREE_DAYS, 2)],
	fog: [openFog('f1', 'How long are build logs kept?', null, THREE_DAYS)],
	entries: [
		entry({
			id: 'e5',
			title: 'Desktop app builds for Linux',
			workflow: 'work',
			status: 'todo',
			created_at: minutesAgo(THREE_DAYS + 60),
			versions: [
				v(THREE_DAYS + 60, ['created'], 'Build it.', 'todo', 'Desktop app builds for Linux')
			]
		}),
		entry({
			id: 'e4',
			title: 'Cache the Linux release image',
			workflow: 'work',
			status: 'queued',
			created_at: minutesAgo(THREE_DAYS + 90),
			versions: [
				v(
					THREE_DAYS + 90,
					['created'],
					'Keep the image between builds.',
					'queued',
					'Cache the Linux release image'
				)
			]
		}),
		entry({
			id: 'e30',
			title: 'Which runner size do releases use?',
			workflow: 'question',
			status: 'asked',
			created_at: minutesAgo(THREE_DAYS),
			versions: [
				v(
					THREE_DAYS,
					['created'],
					'Pick a runner size.',
					'asked',
					'Which runner size do releases use?',
					note('The size of the machine releases build on.', '1. 8 cores.\n2. 4 cores.')
				)
			]
		})
	]
};

/** How many machines the workspace is linked on: none, unless a URL or a test asks. */
let count: 0 | 2 | 3 = 0;

/** The other machines' parts, by machine name, as the backend orders them. */
const others = (): Held[] =>
	count === 0 ? [] : count === 2 ? [omarchyPart] : [buildBoxPart, omarchyPart];

/** The other machine's part the read in progress is of, if it's linked. */
export const linkedPart = (machine: string | null): Held | undefined =>
	others().find((held) => held.machine.id === machine);

/** Links the fixtures' orc-notes on this many machines, or on none. */
export function linkOn(machines: 0 | 2 | 3): void {
	count = machines;
}

/** Whose an item of the shared workspace is. */
const marks = (machine: MachineRef, target: string): Required<Marks> => ({
	machine,
	workspace: SHARED,
	read_only: machine.id !== thisMachine.id,
	reference: `orcnotes://${encodeURIComponent(machine.name)}@${SHARED}${target}`
});

function partsOf(): Part[] {
	return [
		{ machine: thisMachine, workspace: SHARED, read_only: false, as_of: null, stopped: null },
		...others().map(({ machine }) => ({
			machine,
			workspace: SHARED,
			read_only: true,
			as_of: minutesAgo(machine.id === buildBoxMachine.id ? THREE_DAYS : 2),
			stopped:
				machine.id === buildBoxMachine.id
					? {
							machine: machine.id,
							seq: 41,
							why: 'operation 41 has a kind this version of Orc Notes does not know: entry_merge',
							cause: 'unreadable' as const
						}
					: null
		}))
	];
}

type Merged = { machine: MachineRef; entry: string; title: string };

/** This machine's e4, which the other machines' duplicates are merged into. */
const kept: Merged = {
	machine: thisMachine,
	entry: 'e4',
	title: 'Desktop app track (Tauri + SvelteKit, read-only)'
};

/** Each duplicate merged into `kept`, and whether it changed since. */
const duplicates = (): (Merged & { changed: boolean })[] => [
	...(count === 3
		? [
				{
					machine: buildBoxMachine,
					entry: 'e5',
					title: 'Desktop app builds for Linux',
					changed: true
				}
			]
		: []),
	...(count > 0
		? [{ machine: omarchyMachine, entry: 'e32', title: 'Build the desktop app', changed: false }]
		: [])
];

const placeOf = ({ machine, entry, title }: Merged) => ({
	entry,
	title,
	...marks(machine, `/entry/${entry}`)
});

const merge = (side: Merged, changed: boolean): Merge => ({
	...placeOf(side),
	adopted: false,
	reason: 'The same app, tracked on two machines.',
	merged_by: thisMachine,
	merged_at: minutesAgo(30),
	changed_since: changed
});

/** What `machine`'s entry `id` gains from the merges it's a side of. */
function mergesOf(machine: MachineRef, id: string): Pick<EntrySummary, 'merged' | 'merged_into'> {
	if (machine.id === kept.machine.id && id === kept.entry)
		return { merged: duplicates().map((one) => merge(one, one.changed)) };
	const own = duplicates().find((one) => one.machine.id === machine.id && one.entry === id);
	return own ? { merged_into: merge(kept, own.changed) } : {};
}

/** Whether a list leaves out `machine`'s entry `id`, as merged and unchanged. */
const leftOut = (machine: MachineRef, id: string) =>
	mergesOf(machine, id).merged_into?.changed_since === false;

type Args = Record<string, unknown>;
/** Reads a command from one machine's part, this machine's for null. */
type Read = (machine: string | null, command: string, args: Args) => unknown;

const newest =
	<T>(at: (item: T) => string) =>
	(a: T, b: T) =>
		Date.parse(at(b)) - Date.parse(at(a));

/**
 * What a command answers for the shared workspace, joined from each part as the
 * backend joins them, or undefined for one that reads a single machine's.
 */
export function joinLinked(command: string, args: Args, read: Read): unknown {
	if (count === 0) return undefined;
	const machines = [thisMachine, ...others().map((held) => held.machine)];
	/** Each part's answer, with the machine it's from. */
	const each = <T>(command: string, args: Args) =>
		machines.map((machine) => ({
			machine,
			value: read(machine.id === thisMachine.id ? null : machine.id, command, args) as T
		}));
	const joined = { parts: partsOf(), not_here_yet: 0 };
	const listed = (filter: Args) =>
		each<{ entries: EntrySummary[]; fog: FogItem[] }>('entries', { workspace: SHARED, filter });
	const entriesOf = (filter: Args) =>
		listed(filter)
			.flatMap(({ machine, value }) =>
				value.entries
					.filter((e) => !leftOut(machine, e.id))
					.map((e) => ({ ...e, ...marks(machine, `/entry/${e.id}`), ...mergesOf(machine, e.id) }))
			)
			.sort(newest((e) => e.updated_at));
	const allSessions = () => [
		...sessions.map((s) => ({ ...s, ...marks(thisMachine, `/session/${s.name}`) })),
		...others().flatMap(({ machine, sessions }) =>
			sessions.map((s) => ({ ...s, ...marks(machine, `/session/${s.name}`) }))
		)
	];

	if (command === 'workspaces') {
		const { workspaces: cards, deleted } = read(null, command, args) as {
			workspaces: WorkspaceCard[];
			deleted: unknown[];
		};
		const own = cards.find((card) => card.name === SHARED && !card.read_only)!;
		const open = allSessions().filter((s) => s.state === 'open');
		const card: WorkspaceCard = {
			...own,
			...joined,
			machine: thisMachine,
			last_activity_at: minutesAgo(9),
			open_sessions: open.length,
			waiting_on_human: entriesOf({ needs_human: true }).length,
			reference: marks(thisMachine, '').reference,
			sessions: open,
			machines: own.machines
				.filter((place) => machines.some((machine) => machine.id === place.machine.id))
				.map((place) => (place.home ? place : { ...place, relation: 'linked' as const }))
		};
		return {
			workspaces: [
				card,
				...cards.filter((other) => other.name !== SHARED).map((other) => ({ ...other }))
			],
			deleted
		};
	}
	if (command === 'waiting_on_you') {
		const { workspaces: groups } = read(null, command, args) as {
			workspaces: { workspace: string; entries: unknown[] }[];
		};
		const mine = {
			workspace: SHARED,
			entries: entriesOf({ needs_human: true }).map((e) => ({ ...e, waiting_since: e.updated_at })),
			machine: thisMachine,
			read_only: false,
			...joined
		};
		const all = [mine, ...groups.filter((group) => group.workspace !== SHARED)];
		return { total: all.reduce((n, g) => n + g.entries.length, 0), workspaces: all };
	}
	if (args.workspace !== SHARED) return undefined;
	switch (command) {
		case 'workspace': {
			const { name, repo_root, created_at, last_activity_at } = workspaces.find(
				(w) => w.name === SHARED
			)!;
			const part = joined.parts.find((p) => p.machine?.id === args.machine);
			return {
				workspace: { name, repo_root, created_at, last_activity_at },
				sessions: allSessions(),
				workflows: count === 3 ? linkedWorkflows : workflows,
				reference: marks(thisMachine, '').reference,
				...joined,
				...(part ? { held_on: part } : {})
			};
		}
		case 'entry': {
			const machine = machines.find((m) => m.id === args.machine) ?? thisMachine;
			const id = String(args.entry);
			const shown = read(machine.id === thisMachine.id ? null : machine.id, command, args) as {
				entry: EntryDetail;
			};
			const { related_to, blocked_by } = shown.entry;
			return {
				...shown,
				entry: { ...shown.entry, ...mergesOf(machine, id) },
				kept: Object.fromEntries(
					[...related_to, ...blocked_by]
						.filter((linked) => leftOut(machine, linked))
						.map((linked) => [linked, placeOf(kept)])
				)
			};
		}
		case 'entries': {
			const filter = (args.filter ?? {}) as Args;
			if (filter.session || filter.parent) return undefined;
			return {
				entries: entriesOf(filter),
				fog: listed(filter).flatMap(({ machine, value }) =>
					value.fog.map((f) => ({ ...f, ...marks(machine, ''), reference: undefined }))
				)
			};
		}
		case 'map': {
			const scope = (args.scope ?? {}) as Args;
			if (scope.session || scope.entry) return undefined;
			return {
				scope: 'workspace',
				entry: null,
				sessions: each<MapResult>(command, args).flatMap(({ machine, value }) =>
					value.sessions.map((lane) => ({
						...lane,
						...marks(machine, `/session/${lane.session}`),
						entries: lane.entries.filter((e) => !leftOut(machine, e.id))
					}))
				)
			};
		}
		case 'activity': {
			if (args.session) return undefined;
			// This machine's feed pages; the others' fit on the first page.
			const before = (args.before as Record<string, number> | undefined)?.[thisMachine.id];
			const pages = each<{ items: Item[]; next_before: number | null }>(command, {
				...args,
				before
			}).filter(({ machine }) => before === undefined || machine.id === thisMachine.id);
			const next = pages[0].value.next_before;
			return {
				items: pages
					.flatMap(({ machine, value }) =>
						value.items.map((item) => ({
							...item,
							...marks(machine, `/entry/${item.entry}/version/${item.version}`)
						}))
					)
					.sort(newest((item) => item.written_at)),
				next_before: next === null ? null : { [thisMachine.id]: next }
			};
		}
		case 'workspace_delete_preview':
			return {
				refused: {
					code: 'WORKSPACE_LINKED',
					message: `The workspace '${SHARED}' is linked with the ${others().length === 1 ? 'one' : 'ones'} on ${others()
						.map((held) => held.machine.name)
						.join(
							' and '
						)}, so it can't be deleted; nothing was changed. Unlink it first, with \`orcnotes workspace unlink --reason <text>\` in its checkout, then delete it.`
				}
			};
		default:
			return undefined;
	}
}

type Item = { entry: string; version: number; written_at: string };
