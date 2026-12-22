// Dev-only fixture backend: answers every command in the contract from the
// invented data in data.ts, so `pnpm dev` in a plain browser shows every
// screen before the backend's commands exist. The root layout installs it
// only when import.meta.env.DEV is set outside Tauri, so it's never in a
// build. Every result keeps the contract's shapes (types.ts) exactly.
import { emit } from '@tauri-apps/api/event';
import { mockIPC } from '@tauri-apps/api/mocks';
import type {
	ActivityItem,
	CloseBehaviour,
	EntryDetail,
	EntrySummary,
	Filter,
	FogItem,
	Group,
	Harness,
	Instruction,
	MapNode,
	Rollup,
	MachinePlace,
	MapResult,
	ReferenceTarget,
	Session,
	SessionOverview,
	SetupOptions,
	SkillStatus,
	SyncStatus,
	Version,
	WorkspaceCard
} from '../types';
import setupPrompts from './setup-prompts.json';
import {
	entries,
	fog,
	instructions,
	removedMachineInstructions,
	logLines,
	minutesAgo,
	sessions,
	workflows,
	workspaces,
	omarchyMachine,
	thisMachine,
	omarchyEntries,
	manySharedEntries,
	manySharedMachines,
	manySharedSessions,
	sharedEntries,
	sharedMachines,
	sharedSessions,
	stoppedWorkspaces,
	syncConflicts,
	unfinalVersions,
	type FixtureEntry
} from './data';

const APP_VERSION = '0.1.0';
const SKILL_HASH = '4f1c2a9e7b3d5c80';
const skill: SkillStatus = {
	harness: 'claude-code',
	path: '~/.claude/skills/orcnotes/SKILL.md',
	installed: true,
	version: '0.0.9',
	content: '0be7a41d93c2e6f5',
	copy: 'outdated'
};
// The settings the CLI and the app share, as the core keeps them.
const updateSettings = {
	check_for_updates: true,
	last_checked_at: null as string | null,
	last_attempted_at: null as string | null,
	latest_release: null as string | null,
	acknowledged_releases: [] as string[]
};
/**
 * The platform the fixtures report: macOS, as the app is built for first,
 * unless a test asks for Linux, where the system package manager updates the
 * app (release-arch-linux FR-007).
 */
let fixturePlatform: 'macos' | 'linux' = 'macos';

export function setFixturePlatform(platform: 'macos' | 'linux'): void {
	fixturePlatform = platform;
}

/**
 * The database state the fixtures report: ready, unless a test or a dev URL
 * asks for one of the screens that stand in for the app's views.
 */
let fixtureDatabase: 'ready' | 'missing' | 'older' | 'newer' = 'ready';

export function setFixtureDatabase(state: 'ready' | 'missing' | 'older' | 'newer'): void {
	fixtureDatabase = state;
}

/**
 * The commands that read this machine's database, which the app refuses
 * with `DATABASE_MISSING` while there's none, as on a fresh install (issue
 * #214). The rest, which Add a project and Settings call, answer.
 */
const readsDatabase = new Set([
	'workspaces',
	'waiting_on_you',
	'workspace',
	'entries',
	'map',
	'entry',
	'human_note',
	'history',
	'version',
	'compare',
	'activity',
	'session_log',
	'session_overview',
	'harnesses',
	'machine_instructions',
	'workspace_instructions',
	'build_reference',
	'resolve_reference',
	'workspace_delete_preview',
	'workspace_delete'
]);

/**
 * Whether the fixtures report this machine connected, with its copy of the
 * MacBook Pro stopped at the long reason 0.5.0 gave (issue #114): only when
 * a layout test or a dev URL asks, with `?sync=stopped`.
 */
let fixtureSyncStopped = false;

export function setFixtureSyncStopped(stopped: boolean): void {
	fixtureSyncStopped = stopped;
}

/**
 * Whether the fixtures report this machine's sync conflicts and two
 * workspaces whose sync stopped (sync-service FR-042): only when a test or a
 * dev URL asks, with `?sync=conflicts`.
 */
let fixtureSyncConflicts = false;

export function setFixtureSyncConflicts(held: boolean): void {
	fixtureSyncConflicts = held;
}

/**
 * Whether this machine's orc-notes is shared (sync-service FR-042): `yes`
 * with Omarchy and the Build box, whose Omarchy session wrote in it, and
 * `many` with two more machines, with long names. Only when a test or a dev
 * URL asks, with `?shared=yes` or `?shared=many`.
 */
let fixtureShared: 'no' | 'yes' | 'many' = 'no';

export function setFixtureShared(shared: 'no' | 'yes' | 'many'): void {
	fixtureShared = shared;
}

/** What sharing adds to `workspace` as the call in progress reads it, or null. */
function sharedIn(workspace: string) {
	if (fixtureShared === 'no' || reading !== null || workspace !== 'orc-notes') return null;
	return fixtureShared === 'many'
		? { machines: manySharedMachines, sessions: manySharedSessions, entries: manySharedEntries }
		: { machines: sharedMachines, sessions: sharedSessions, entries: sharedEntries };
}

/** The workspace's sessions: this machine's, then those of the machines it's shared with. */
function sessionsOf(workspace: string): Session[] {
	const shared = sharedIn(workspace);
	if (!shared) return sessions;
	return [...sessions.map((s) => ({ ...s, machine: thisMachine })), ...shared.sessions];
}

/** A card as the backend gives it: a shared one names the machines that share it. */
function cardOf(card: WorkspaceCard): WorkspaceCard {
	const shared = card.read_only ? null : sharedIn(card.name);
	if (!shared) return card;
	const [home, ...elsewhere] = card.machines;
	const places = shared.machines.map((machine, i): MachinePlace => ({
		machine: { ...machine, slot: i + 2 },
		this: false,
		home: false,
		relation: 'shared',
		status: i === 0 ? 'live' : 'seen',
		last_seen: minutesAgo(i * 95),
		workspace: card.name,
		location: null
	}));
	const others = elsewhere.filter((place) => place.machine.id === omarchyMachine.id);
	const open = sessionsOf(card.name).filter((session) => session.state === 'open');
	return {
		...card,
		open_sessions: open.length,
		sessions: open.map(({ name, harness, machine }) => ({
			name,
			harness,
			machine: machine ?? null
		})),
		waiting_on_human: list(card.name).filter((e) => !e.deleted && summary(e).needs_human).length,
		machine: thisMachine,
		shared_with: shared.machines,
		machines: [home, ...places, ...others]
	};
}

/** Where a version stands in a shared workspace: who wrote it, and whether it's final. */
function standing(workspace: string, e: FixtureEntry, version: number) {
	const shared = sharedIn(workspace);
	if (!shared) return { written_on: null, final: true };
	const session = e.versions[version - 1].session;
	const theirs = shared.sessions.find((s) => s.name === session)?.machine;
	return {
		written_on: (theirs ?? thisMachine).name,
		final: !unfinalVersions.has(`${e.id}/${version}`)
	};
}

/**
 * A delete waiting unsent for the service this machine was on, so Settings ›
 * Sync's Connect and Disconnect are refused until it's abandoned
 * (workspace-delete FR-014), for the screenshots.
 */
let fixtureDeletesUnsent = false;

export function setFixtureDeletesUnsent(unsent: boolean): void {
	fixtureDeletesUnsent = unsent;
}

/** A delete the backend refuses as a copy source, for the screenshots. */
let fixtureDeleteRefused = false;

export function setFixtureDeleteRefused(refused: boolean): void {
	fixtureDeleteRefused = refused;
}

/** `SYNC_DELETE_UNSENT` for `step`, in the CLI's words. */
function deletesUnsent(step: string): Refusal {
	return new Refusal(
		'SYNC_DELETE_UNSENT',
		`the user deleted the workspaces 'tmp-scratch' here, but their deletes haven't reached https://old.example.org yet, and ${step} would leave them on it and its other machines for good; nothing was changed. Connect to https://old.example.org again first, with a new connect token for this machine from its web UI, so the deletes reach it.`,
		{
			workspaces: ['tmp-scratch'],
			service: 'https://old.example.org',
			step: step.startsWith('connecting') ? 'switch' : 'leave',
			to: step.startsWith('connecting') ? 'https://new.example.org' : null,
			can_send: step.startsWith('connecting'),
			token_used: step.startsWith('connecting')
		}
	);
}

/**
 * Whether this machine keeps instructions from a machine the sync service no
 * longer lists, which don't apply here: only when a layout test or a dev URL
 * asks, with `?instructions=removed`.
 */
let fixtureRemovedMachine = false;

export function setFixtureRemovedMachine(removed: boolean): void {
	fixtureRemovedMachine = removed;
}

/**
 * Whether the last check found a newer release than the fixtures' app, which
 * the sidebar then offers: only when a layout test or a dev URL asks, with
 * `?update=newer`.
 */
export function setFixtureNewerRelease(newer: boolean): void {
	updateSettings.last_checked_at = newer ? '2026-12-08T09:00:00.000Z' : null;
	updateSettings.latest_release = newer ? NEWER_RELEASE : null;
}

const NEWER_RELEASE = '0.1.1';

/**
 * How long Check now takes in the fixtures: at once, unless a dev URL asks
 * for a slow one with `?check=slow`, so its checking state can be seen.
 */
let fixtureCheckMs = 0;

export function setFixtureSlowCheck(slow: boolean): void {
	fixtureCheckMs = slow ? 60_000 : 0;
}

/**
 * What closing the window does in the fixtures, and whether a bar shows the
 * tray icon: always, unless a layout test or a dev URL asks for a Linux
 * desktop with none, with `?tray=none` (close-to-menu-bar FR-009).
 */
const closeSettings = { on_close: 'ask' as CloseBehaviour, can_keep_running: true };

export function setFixtureNoTray(none: boolean): void {
	closeSettings.can_keep_running = !none;
}

/**
 * Asks the app to show the close prompt, as the backend does when the
 * window is closed with the close behaviour set to ask. The layout tests
 * and the screenshots call it through `window.__fixtures`, in development
 * only.
 */
export function requestClose(): Promise<void> {
	return emit('close-requested');
}

/** Global and machine instructions, then harness ones by harness, as the core groups them. */
function grouped(list: Instruction[]) {
	const byHarness = new Map<string, Instruction[]>();
	for (const i of list.filter((i) => i.layer === 'harness')) {
		byHarness.set(i.harness!, [...(byHarness.get(i.harness!) ?? []), i]);
	}
	return {
		global: list.filter((i) => i.layer === 'global' || i.layer === 'machine'),
		harness: [...byHarness].map(([harness, instructions]) => ({ harness, instructions }))
	};
}

/** The reason 0.5.0 gave for the stop in issue #114, as one long line. */
const stoppedWhy = `replaying an operation raised other holds than it recorded: ${JSON.stringify({
	pending: [
		{
			session: { gid: '01a23b68-0000-7000-8000-000000000001', was: 'orchestrator' },
			instruction: { gid: '01a23b68-0000-7000-8000-000000000050', was: 'i50' },
			moment: 'write',
			write_count: 1304,
			due_at: '2026-12-03T10:17:25.331Z'
		}
	],
	checkpoints: [
		{
			gid: '01a23f9d-2adf-75c6-9e18-5646b6051f2f',
			number: 62,
			opened_by: 'cadence',
			items: ['overdue', 'human_step_misplaced', 'next_step_stale', 'entry_not_updated'].map(
				(kind, number) => ({ gid: `01a23f9d-2adf-75c6-9e18-56${number}`, number, kind })
			)
		}
	],
	friction_pending: []
})} instead of ${JSON.stringify({ pending: [], checkpoints: [], friction_pending: [] })}`;

const stoppedCopy = {
	machine: 'mbp',
	seq: 12,
	why: stoppedWhy,
	version: '0.5.0',
	cause: 'holds_differed' as const
};

const connectedStopped = {
	connected: true,
	connection: {
		service: { url: 'https://sync.example.com', id: 'svc' },
		machine: { id: 'omarchy', name: 'Omarchy', slot: 2 },
		machines: [],
		connected_at: '2026-12-01T10:00:00.000Z',
		removed_at: null
	},
	last_disconnect: null,
	stream: { state: 'live' as const, since: '2026-12-04T09:00:00.000Z' },
	machines: [
		{
			id: 'omarchy',
			name: 'Omarchy',
			slot: 2,
			version: '0.5.0',
			status: 'live',
			last_seen: null,
			this: true
		},
		{
			id: 'mbp',
			name: 'MacBook Pro',
			slot: 1,
			version: '0.5.0',
			status: 'live',
			last_seen: null,
			this: false
		}
	],
	service_version: '0.5.0',
	skew_seconds: 0,
	stopped: [stoppedCopy],
	update_required: null,
	conflicts: [],
	stopped_workspaces: [],
	to_share: [],
	to_share_machine: { instructions: [], friction_policies: [] },
	to_renumber: [],
	renumbered: []
} satisfies SyncStatus;

/** This machine connected, holding sync conflicts and two workspaces whose sync stopped. */
const connectedConflicts: SyncStatus = {
	...connectedStopped,
	connection: {
		...connectedStopped.connection,
		machine: { ...thisMachine, slot: 1 }
	},
	machines: [
		{ ...thisMachine, slot: 1, version: '0.6.0', status: 'live', last_seen: null, this: true },
		{ ...omarchyMachine, slot: 2, version: '0.6.0', status: 'live', last_seen: null, this: false },
		{
			...sharedMachines[1],
			slot: 3,
			version: '0.6.0',
			status: 'seen',
			last_seen: minutesAgo(190),
			this: false
		}
	],
	service_version: '0.6.0',
	stopped: [],
	conflicts: syncConflicts,
	stopped_workspaces: stoppedWorkspaces
};

const linuxUpdates = {
	enabled: false,
	delivery: 'package_manager' as const,
	package_update_commands: [
		'cd "$(mktemp -d)"',
		'git clone --depth 1 https://github.com/Hexsis-LLC/orc-notes.git',
		'cd orc-notes/packaging/aur/orc-notes-bin',
		'makepkg -si'
	],
	reason: "Orc Notes updates with your system's package manager, so the app checks for nothing."
};

const updateStatus = () => ({
	enabled: true,
	delivery: 'app_updater' as 'app_updater' | 'package_manager',
	package_update_commands: [] as string[],
	reason: updateSettings.check_for_updates
		? null
		: 'Update checks are off. Turn on Check for updates automatically, or run `orcnotes update checks on`.',
	settings: { ...updateSettings },
	settings_path: '~/Library/Application Support/com.hexsis.orcnotes/settings.json',
	availability: !updateSettings.latest_release
		? { state: 'unknown' as const }
		: updateSettings.latest_release === APP_VERSION
			? { state: 'up_to_date' as const }
			: { state: 'newer' as const, version: updateSettings.latest_release },
	repository: 'Hexsis-LLC/orc-notes',
	install: { state: 'idle' as const },
	checking: false,
	...(fixturePlatform === 'linux' ? linuxUpdates : {})
});

class Refusal {
	constructor(
		readonly code: string,
		readonly message: string,
		readonly details: Record<string, unknown> | null = null
	) {}
}

function statusOf(workflow: string, status: string): { group: Group; needs_human: boolean } {
	const found = workflows.find((w) => w.name === workflow)?.statuses.find((s) => s.name === status);
	return { group: found?.group ?? 'todo', needs_human: found?.needs_human ?? false };
}

/**
 * The machine whose read-only copy the call in progress reads, or null for
 * this machine's: the fixtures' copy of Omarchy holds its own orc-notes,
 * which starts as this machine's entries and keeps them through a rename of
 * this machine's (sync-service FR-030).
 */
let reading: string | null = null;
const copies: Record<string, Record<string, FixtureEntry[]>> = {};

function list(workspace: string): FixtureEntry[] {
	const found = reading ? copies[reading]?.[workspace] : entries[workspace];
	if (!found)
		throw new Refusal('WORKSPACE_NOT_FOUND', `No workspace named ${workspace}.`, { workspace });
	const shared = sharedIn(workspace);
	return shared ? [...found, ...shared.entries] : found;
}

function find(workspace: string, id: string): FixtureEntry {
	const found = list(workspace).find((e) => e.id === id);
	if (!found)
		throw new Refusal('ENTRY_NOT_FOUND', `No entry ${id} in ${workspace}.`, { entry: id });
	return found;
}

/** The workspace's entries, here or in a copy, that hold `e`. */
function home(e: FixtureEntry): FixtureEntry[] {
	const lists = [...Object.values(entries), ...Object.values(copies).flatMap(Object.values)];
	return lists.find((l) => l.includes(e)) ?? [];
}

/** The deadline warning every fixture workspace keeps: two days, the default. */
const DEADLINE_WARNING = 2 * 24 * 60 * 60_000;

/**
 * An entry's park and deadline as the core reads them (wake-triggers-deadlines
 * FR-001, FR-011, FR-019): parked while its revisit time is ahead and its
 * trigger unfinished, each where it has one.
 */
function parkAndDeadline(e: FixtureEntry, group: Group) {
	const now = Date.now();
	const trigger = e.wake_on ? home(e).find((t) => t.id === e.wake_on) : undefined;
	const wake_on = trigger
		? {
				entry: trigger.id,
				title: trigger.title,
				finished: trigger.deleted || statusOf(trigger.workflow, trigger.status).group === 'done'
			}
		: null;
	const parked =
		group !== 'done' &&
		(e.revisit_at !== undefined || wake_on !== null) &&
		(e.revisit_at === undefined || Date.parse(e.revisit_at) > now) &&
		(wake_on === null || !wake_on.finished);
	const due = e.deadline_at ? Date.parse(e.deadline_at) : null;
	const finished = Date.parse(e.versions[e.versions.length - 1].written_at);
	const deadline_state =
		due === null
			? null
			: group === 'done'
				? finished <= due
					? ('met' as const)
					: ('missed' as const)
				: due <= now
					? ('passed' as const)
					: due - now <= DEADLINE_WARNING
						? ('near' as const)
						: ('later' as const);
	return {
		parked,
		revisit_at: e.revisit_at ?? null,
		wake_on,
		park_reason: e.park_reason ?? null,
		deadline_at: e.deadline_at ?? null,
		deadline_state
	};
}

/**
 * When `e`'s deadline comes within the warning, as the app's Waiting on you
 * and entry reads give it: null without a deadline or once it finished.
 */
function deadlineNearAt(e: FixtureEntry): string | null {
	if (!e.deadline_at || statusOf(e.workflow, e.status).group === 'done') return null;
	return new Date(Date.parse(e.deadline_at) - DEADLINE_WARNING).toISOString();
}

/**
 * When `e` began waiting on the person: the first of its latest versions
 * whose status all needs the person, as the core reads it.
 */
function waitingSince(e: FixtureEntry): string | null {
	let since: string | null = null;
	for (const version of [...e.versions].reverse()) {
		if (!statusOf(e.workflow, version.status).needs_human) break;
		since = version.written_at;
	}
	return since;
}

/** While orc-notes is shared, each entry's owner, whose sessions are named apart. */
function ownerOf(session: string): Pick<EntrySummary, 'owner'> {
	const found = sessionsOf('orc-notes').find((s) => s.name === session);
	return found?.machine
		? { owner: { session, harness: found.harness, machine: found.machine } }
		: {};
}

function summary(e: FixtureEntry): EntrySummary {
	const last = e.versions[e.versions.length - 1];
	const { group, needs_human } = statusOf(e.workflow, e.status);
	return {
		id: e.id,
		title: e.title,
		workflow: e.workflow,
		status: e.status,
		status_group: group,
		needs_human,
		session: e.session,
		parent: e.parent,
		version: e.versions.length,
		updated_at: last.written_at,
		deleted: e.deleted,
		has_human_note: last.human_note !== null,
		...ownerOf(e.session),
		...parkAndDeadline(e, group)
	};
}

function detail(e: FixtureEntry): EntryDetail {
	const last = e.versions[e.versions.length - 1];
	return {
		...summary(e),
		body: last.body,
		blocked_by: e.blocked_by,
		related_to: e.related_to,
		created_at: e.created_at
	};
}

function matches(e: FixtureEntry, filter: Filter): boolean {
	const s = summary(e);
	if (filter.deleted ? !e.deleted : e.deleted) return false;
	if (!filter.all && !filter.deleted && s.status_group === 'done') return false;
	if (filter.session && e.session !== filter.session) return false;
	if (filter.workflow && e.workflow !== filter.workflow) return false;
	if (filter.status && e.status !== filter.status) return false;
	if (filter.group && s.status_group !== filter.group) return false;
	if (filter.needs_human && !s.needs_human) return false;
	if (filter.parent && e.parent !== filter.parent) return false;
	if (filter.text) {
		const text = filter.text.toLowerCase();
		const body = e.versions[e.versions.length - 1].body.toLowerCase();
		if (!e.title.toLowerCase().includes(text) && !body.includes(text)) return false;
	}
	return true;
}

function fogFor(workspace: string): FogItem[] {
	return fog[workspace] ?? [];
}

/** What's inside an entry at any depth, as the core rolls it up (FR-040). */
function rollupOf(workspace: string, e: FixtureEntry): Rollup | null {
	const all = list(workspace).filter((c) => !c.deleted);
	const groupOf = (id: string) => {
		const found = all.find((c) => c.id === id);
		return found ? statusOf(found.workflow, found.status).group : 'done';
	};
	const rollup: Rollup = { waiting: [], done: 0, total: 0, open_fog: 0, blocked: 0 };
	const stack = all.filter((c) => c.parent === e.id);
	if (stack.length === 0) return null;
	while (stack.length) {
		const next = stack.pop()!;
		const { group, needs_human } = statusOf(next.workflow, next.status);
		rollup.total += 1;
		if (group === 'done') rollup.done += 1;
		if (needs_human) rollup.waiting.push({ id: next.id, title: next.title, parent: next.parent });
		if (group === 'todo' && next.blocked_by.some((b) => groupOf(b) !== 'done')) rollup.blocked += 1;
		rollup.open_fog += fogFor(workspace).filter(
			(f) => f.entry === next.id && f.resolution === null
		).length;
		stack.push(...all.filter((c) => c.parent === next.id));
	}
	rollup.waiting.sort((a, b) => Number(a.id.slice(1)) - Number(b.id.slice(1)));
	return rollup;
}

function node(workspace: string, e: FixtureEntry): MapNode {
	const s = summary(e);
	return {
		id: e.id,
		title: e.title,
		session: e.session,
		status: e.status,
		status_group: s.status_group,
		needs_human: s.needs_human,
		has_human_note: s.has_human_note,
		blocked_by: e.blocked_by,
		children: list(workspace)
			.filter((c) => c.parent === e.id && !c.deleted)
			.map((c) => node(workspace, c)),
		fog: fogFor(workspace).filter((f) => f.entry === e.id),
		rollup: rollupOf(workspace, e)
	};
}

function map(workspace: string, scope: { session?: string; entry?: string }): MapResult {
	if (scope.entry) {
		return { scope: 'entry', entry: node(workspace, find(workspace, scope.entry)), sessions: [] };
	}
	const names = scope.session
		? [scope.session]
		: [...new Set(list(workspace).map((e) => e.session))];
	return {
		scope: scope.session ? 'session' : 'workspace',
		entry: null,
		sessions: names.map((session) => ({
			session,
			entries: list(workspace)
				.filter((e) => e.session === session && e.parent === null && !e.deleted)
				.map((e) => node(workspace, e)),
			fog: fogFor(workspace).filter((f) => f.session === session && f.entry === null)
		}))
	};
}

/** A unified line diff in the core's shape (similar's unified_diff), or null when equal. */
function lineDiff(before: string, after: string, from: number, to: number): string | null {
	if (before === after) return null;
	const a = before.split('\n');
	const b = after.split('\n');
	const lcs = Array.from({ length: a.length + 1 }, () => new Array<number>(b.length + 1).fill(0));
	for (let i = a.length - 1; i >= 0; i--)
		for (let j = b.length - 1; j >= 0; j--)
			lcs[i][j] = a[i] === b[j] ? lcs[i + 1][j + 1] + 1 : Math.max(lcs[i + 1][j], lcs[i][j + 1]);
	const lines: string[] = [];
	let i = 0;
	let j = 0;
	while (i < a.length || j < b.length) {
		if (i < a.length && j < b.length && a[i] === b[j]) {
			lines.push(` ${a[i++]}`);
			j++;
		} else if (j < b.length && (i === a.length || lcs[i][j + 1] >= lcs[i + 1][j])) {
			lines.push(`+${b[j++]}`);
		} else {
			lines.push(`-${a[i++]}`);
		}
	}
	return (
		[
			`--- version ${from}`,
			`+++ version ${to}`,
			`@@ -1,${a.length} +1,${b.length} @@`,
			...lines
		].join('\n') + '\n'
	);
}

function versionOf(workspace: string, id: string, n: number) {
	const e = find(workspace, id);
	const found = e.versions[n - 1];
	if (!found)
		throw new Refusal('VERSION_NOT_FOUND', `${id} has no version ${n}.`, { entry: id, version: n });
	return { e, found };
}

function version(workspace: string, id: string, n: number): Version {
	const { e, found } = versionOf(workspace, id, n);
	const { group, needs_human } = statusOf(e.workflow, found.status);
	return {
		entry: e.id,
		version: n,
		written_at: found.written_at,
		session: found.session,
		changed: found.changed,
		...standing(workspace, e, n),
		snapshot: {
			title: found.title,
			body: found.body,
			workflow: e.workflow,
			status: found.status,
			status_group: group,
			needs_human,
			session: e.session,
			parent: e.parent,
			blocked_by: e.blocked_by,
			related_to: e.related_to,
			deleted: n === e.versions.length ? e.deleted : false,
			has_human_note: found.human_note !== null
		}
	};
}

function activity(
	workspace: string,
	session?: string,
	before?: number
): { items: ActivityItem[]; next_before: number | null } {
	let id = 0;
	const all: ActivityItem[] = [];
	for (const e of list(workspace)) {
		e.versions.forEach((ver, index) => {
			all.push({
				version_id: 0,
				entry: e.id,
				title: ver.title,
				version: index + 1,
				session: ver.session,
				written_at: ver.written_at,
				changed: ver.changed,
				final: standing(workspace, e, index + 1).final
			});
		});
	}
	// Pad the feed so it pages: older, invented edits to e4.
	for (let k = 0; k < 140; k++) {
		all.push({
			version_id: 0,
			entry: 'e4',
			title: 'Desktop app track (Tauri + SvelteKit, read-only)',
			version: 1,
			session: 'orchestrator',
			written_at: new Date(
				Date.parse(all[0]?.written_at ?? new Date().toISOString()) - (3000 + k * 30) * 60_000
			).toISOString(),
			changed: ['body'],
			final: true
		});
	}
	all.sort((x, y) => Date.parse(x.written_at) - Date.parse(y.written_at));
	for (const item of all) item.version_id = ++id;
	all.reverse();
	const shown = all.filter(
		(item) =>
			(!session || item.session === session) && (before === undefined || item.version_id < before)
	);
	const page = shown.slice(0, 100);
	return { items: page, next_before: shown.length > 100 ? page[page.length - 1].version_id : null };
}

function sessionLog(workspace: string, session: string, before?: number) {
	const lines = (logLines[`${workspace}/${session}`] ?? []).filter(
		(l) => before === undefined || l.row < before
	);
	const page = lines.slice(0, 100);
	return { lines: page, next_before: lines.length > 100 ? page[page.length - 1].row : null };
}

/**
 * A session's Overview (session-overview-harness FR-017): this machine's
 * orchestrator moved from Claude Code to T3 Code; in Omarchy's copy it
 * moved from Codex to Pi, a harness registered there, and its context check
 * is due. A closed session's check doesn't run.
 */
function sessionOverview(workspace: string, name: string): SessionOverview {
	const found = sessionsOf(workspace).find((s) => s.name === name);
	if (!found) throw new Refusal('SESSION_NOT_FOUND', `No session named ${name} in ${workspace}.`);
	const machine = reading ? omarchyMachine : (found.machine ?? thisMachine);
	const copy = reading !== null;
	const harness = copy ? 'pi' : found.harness;
	const session = { ...found, harness, machine };
	const moves =
		name !== 'orchestrator'
			? []
			: copy
				? [{ from: 'codex', to: 'pi', at: minutesAgo(180) }]
				: [{ from: 'claude-code', to: 't3-code', at: minutesAgo(120) }];
	const pendingAt = minutesAgo(copy ? 180 : 120);
	const pending = new Set(copy ? ['i10', 'i1'] : ['i10']);
	const applies = (i: Instruction) => !i.scope?.machine || i.scope.machine.id === machine.id;
	const marked = (list: Instruction[]) =>
		list.map((i) => ({
			...i,
			pending:
				found.state === 'open' && pending.has(i.id)
					? { moment: 'start' as const, due_at: pendingAt }
					: null
		}));
	return {
		session,
		started_in: moves.at(-1)?.from ?? harness,
		moves,
		waiting_count: list(workspace).filter(
			(e) => e.session === name && !e.deleted && summary(e).needs_human
		).length,
		instructions: {
			global: marked(instructions.filter((i) => i.layer === 'global' && applies(i))),
			harness: marked(
				instructions.filter((i) => i.layer === 'harness' && i.harness === harness && applies(i))
			),
			machine: marked(instructions.filter((i) => i.layer === 'machine' && applies(i))),
			workspace: marked(
				workspace === 'orc-notes' ? instructions.filter((i) => i.layer === 'workspace') : []
			)
		},
		check:
			found.state === 'closed'
				? { state: 'closed' }
				: copy
					? { state: 'due', writes_since: 25, every: 25, active_secs: 2520, after_secs: 3600 }
					: {
							state: 'not_due',
							writes_since: 18,
							every: 25,
							active_secs: 19 * 60,
							after_secs: 3600,
							writes_left: 7,
							active_secs_left: 41 * 60
						}
	};
}

/** The built-in harnesses, and Pi, which Omarchy registered (FR-026). */
const fixtureHarnesses: Harness[] = [
	{ id: 'claude-code', name: 'Claude Code', built_in: true, machine: null },
	{ id: 'codex', name: 'Codex', built_in: true, machine: null },
	{ id: 't3-code', name: 'T3 Code', built_in: true, machine: null },
	{ id: 'pi', name: 'Pi', built_in: false, machine: omarchyMachine }
];

const encode = (value: string) =>
	encodeURIComponent(value).replace(
		/[!'()*]/g,
		(c) => `%${c.charCodeAt(0).toString(16).toUpperCase()}`
	);

function buildReference(target: ReferenceTarget): string {
	switch (target.kind) {
		case 'workspace':
			return `orcnotes://${target.workspace}`;
		case 'session':
			return `orcnotes://${target.workspace}/session/${encode(target.session)}`;
		case 'entry':
			return `orcnotes://${target.workspace}/entry/${target.entry}`;
		case 'human_note':
			return `orcnotes://${target.workspace}/entry/${target.entry}/human-note`;
		case 'version':
			return `orcnotes://${target.workspace}/entry/${target.entry}/version/${target.version}`;
		case 'compare':
			return `orcnotes://${target.workspace}/entry/${target.entry}/compare/${target.from}..${target.to}`;
		case 'view': {
			const order: [keyof Filter, string][] = [
				['session', 'session'],
				['workflow', 'workflow'],
				['status', 'status'],
				['group', 'group'],
				['needs_human', 'needs-human'],
				['parent', 'parent'],
				['text', 'text'],
				['all', 'all'],
				['deleted', 'deleted']
			];
			const parts = order
				.filter(([key]) => target.filter[key] !== undefined && target.filter[key] !== false)
				.map(([key, name]) => `${name}=${encode(String(target.filter[key]))}`);
			return `orcnotes://${target.workspace}/entries${parts.length ? `?${parts.join('&')}` : ''}`;
		}
		case 'instruction':
			return target.workspace
				? `orcnotes://${target.workspace}/instruction/${target.instruction}`
				: `orcnotes:///instruction/${target.instruction}`;
	}
}

function resolveReference(reference: string): { route: string } {
	const invalid = () =>
		new Refusal(
			'INVALID_REFERENCE',
			`'${reference}' isn't a valid reference: it must start with orcnotes:// and name something Orc Notes holds.`,
			{ reference }
		);
	// A reference naming Omarchy opens its copy, under /m/<id>; its global
	// or harness instruction is focused on Instructions by machine and ID.
	const qualified = reference.match(/^orcnotes:\/\/([^@/]+)@(.*)$/);
	if (qualified && decodeURIComponent(qualified[1]).toLowerCase() === 'omarchy') {
		const instruction = qualified[2].match(/^\/instruction\/([^/?#]+)$/);
		if (instruction) {
			if (instruction[1] !== 'i20') throw invalid();
			return { route: `/instructions?focus=${omarchyMachine.id}:${instruction[1]}` };
		}
		const { route } = resolveReference(`orcnotes://${qualified[2]}`);
		return { route: route.replace(/^\/w\//, `/m/${omarchyMachine.id}/w/`) };
	}
	const match = reference.match(/^orcnotes:\/\/([a-z0-9-]*)(\/[^?#]*)?(\?[^#]*)?$/);
	if (!match) throw invalid();
	const [, workspace, path = '', query = ''] = match;
	const parts = path.split('/').filter(Boolean);
	if (!workspace) {
		if (
			parts[0] === 'instruction' &&
			instructions.some((i) => i.id === parts[1] && i.layer !== 'workspace')
		)
			return { route: `/instructions?focus=${parts[1]}` };
		throw invalid();
	}
	list(workspace);
	if (parts.length === 0) return { route: `/w/${workspace}` };
	if (parts[0] === 'entries' && parts.length === 1)
		return { route: `/w/${workspace}/list${query}` };
	if (parts[0] === 'session' && parts.length === 2)
		return { route: `/w/${workspace}/list?session=${parts[1]}` };
	if (parts[0] === 'instruction' && parts.length === 2) {
		if (!instructions.some((i) => i.id === parts[1] && i.layer === 'workspace'))
			throw new Refusal('INSTRUCTION_NOT_FOUND', `No instruction ${parts[1]} in ${workspace}.`);
		return { route: `/w/${workspace}/instructions?focus=${parts[1]}` };
	}
	if (parts[0] === 'entry' && parts[1]) {
		find(workspace, parts[1]);
		const base = `/w/${workspace}/entry/${parts[1]}`;
		if (parts.length === 2) return { route: base };
		if (parts[2] === 'human-note' && parts.length === 3) return { route: `${base}/human-note` };
		if (parts[2] === 'version' && parts.length === 4)
			return { route: `${base}/version/${parts[3]}` };
		if (parts[2] === 'compare' && parts.length === 4)
			return { route: `${base}/compare/${parts[3]}` };
	}
	throw invalid();
}

type Args = Record<string, unknown>;

/**
 * What deleting one of this machine's fixture workspaces would remove: its
 * entries, fog, and log, the fixture sessions, and, when another machine
 * holds it too, where it's shared (workspace-delete FR-017).
 */
/** Another machine's fixture workspace, counted from its copy for its row. */
function copyPreview(workspace: string, machine: string) {
	const all = onMachine(machine, () => list(workspace));
	return {
		workspace,
		repo_root: null,
		sessions: sessions.length,
		open_sessions: sessions.filter((session) => session.state === 'open').map((s) => s.name),
		entries: all.length,
		unfinished_entries: all.filter((e) => statusOf(e.workflow, e.status).group !== 'done').length,
		fog_items: 0,
		log_lines: 0,
		workspace_instructions: 0,
		shared: null
	};
}

/** The connect tokens a fixture connect has used, which the service won't take again. */
const usedTokens = new Set<string>();

function deletePreview(workspace: string) {
	const card = workspaces.find((w) => w.name === workspace && !w.read_only);
	if (!card)
		throw new Refusal('WORKSPACE_NOT_FOUND', `no workspace is named '${workspace}'`, { workspace });
	const all = list(workspace);
	const others = card.machines.filter((place) => !place.this);
	return {
		workspace,
		repo_root: card.repo_root,
		sessions: sessions.length,
		open_sessions: sessions.filter((session) => session.state === 'open').map((s) => s.name),
		entries: all.length,
		unfinished_entries: all.filter((e) => statusOf(e.workflow, e.status).group !== 'done').length,
		fog_items: fogFor(workspace).length,
		log_lines: (logLines[workspace] ?? []).length,
		workspace_instructions: instructions.filter((i) => i.layer === 'workspace').length,
		shared:
			others.length > 0
				? {
						service: 'https://sync.example.org',
						machines: others.map((place) => place.machine.name ?? 'another machine')
					}
				: null
	};
}

const databasePath = '~/Library/Application Support/com.hexsis.orcnotes/orcnotes.db';

const handlers: Record<string, (args: Args) => unknown> = {
	database_status: () => ({
		state: fixtureDatabase,
		path: databasePath,
		schema_version: { ready: 3, missing: null, older: 2, newer: 9 }[fixtureDatabase],
		app_schema_version: 3
	}),
	workspaces: () => ({
		workspaces: workspaces.map(cardOf),
		deleted: [...deletedNames].map(([workspace, deleted_at]) => ({
			workspace,
			machine: null,
			deleted_at
		}))
	}),
	workspace_delete_preview: ({ workspace, machine }) =>
		typeof machine === 'string'
			? copyPreview(String(workspace), machine)
			: deletePreview(String(workspace)),
	workspace_delete: ({ workspace, confirm }) => {
		const name = String(workspace);
		if (fixtureDeleteRefused)
			throw new Refusal(
				'WORKSPACE_COPY_SOURCE',
				`The workspace '${name}' is the copy source of 'scratch' on MacBook Pro; deleting it everywhere would break their history on other machines, so it can't be deleted yet.`,
				{ workspace: name }
			);
		if (confirm !== name)
			throw new Refusal(
				'DELETE_NOT_CONFIRMED',
				`Not deleted: you typed '${confirm}', not '${name}'.`,
				{
					workspace: name,
					typed: confirm
				}
			);
		const preview = deletePreview(name);
		workspaces.splice(
			workspaces.findIndex((w) => w.name === name && !w.read_only),
			1
		);
		delete entries[name];
		deletedNames.set(name, new Date().toISOString());
		return {
			deleted: {
				workspace: name,
				repo_root: preview.repo_root,
				checkpointed: true,
				left_service: false
			},
			erasing: preview.shared !== null
		};
	},
	waiting_on_you: () => {
		const waiting = (workspace: string) =>
			list(workspace)
				.filter((e) => !e.deleted && summary(e).needs_human)
				.map((e) => ({
					...summary(e),
					waiting_since: waitingSince(e),
					deadline_near_at: deadlineNearAt(e)
				}))
				.sort((x, y) => Date.parse(y.updated_at) - Date.parse(x.updated_at));
		const groups = Object.keys(entries)
			.map((workspace) => ({
				workspace,
				entries: waiting(workspace),
				machine: sharedIn(workspace) ? thisMachine : null,
				read_only: false
			}))
			.filter((g) => g.entries.length > 0);
		// Omarchy's orc-notes, from its own copy, after this machine's
		// (sync-service FR-030).
		const omarchyCard = workspaces.find((w) => w.read_only && w.machine?.id === omarchyMachine.id);
		const theirs = omarchyCard
			? {
					workspace: omarchyCard.name,
					entries: onMachine(omarchyMachine.id, () => waiting(omarchyCard.name)),
					machine: omarchyMachine,
					read_only: true
				}
			: null;
		const all = theirs && theirs.entries.length > 0 ? [...groups, theirs] : groups;
		return { total: all.reduce((n, g) => n + g.entries.length, 0), workspaces: all };
	},
	workspace: ({ workspace, machine }) => {
		const card = workspaces.find(
			(w) => w.name === workspace && (machine ? w.machine?.id === machine : !w.read_only)
		);
		if (!card) throw new Refusal('WORKSPACE_NOT_FOUND', `No workspace named ${String(workspace)}.`);
		const { name, repo_root, created_at, last_activity_at } = card;
		return {
			workspace: { name, repo_root, created_at, last_activity_at },
			sessions: sessionsOf(name),
			workflows,
			reference: card.reference,
			machine: card.machine ?? thisMachine,
			shared_with: sharedIn(name)?.machines ?? null,
			// Another machine's copy says where the read came from; the
			// fixtures read the same entries for it.
			...(machine && card.machine
				? { held_on: { machine: card.machine, as_of: card.as_of ?? null, stopped: null } }
				: {})
		};
	},
	entries: ({ workspace, filter }) => {
		const f = (filter ?? {}) as Filter;
		return {
			entries: list(String(workspace))
				.filter((e) => matches(e, f))
				.map((e) => ({ ...summary(e), rollup: rollupOf(String(workspace), e) })),
			fog: fogFor(String(workspace)).filter((item) => !f.session || item.session === f.session)
		};
	},
	map: ({ workspace, scope }) =>
		map(String(workspace), (scope ?? {}) as { session?: string; entry?: string }),
	entry: ({ workspace, entry }) => {
		const e = find(String(workspace), String(entry));
		const all = list(String(workspace));
		return {
			entry: { ...detail(e), deadline_near_at: deadlineNearAt(e) },
			children: all.filter((c) => c.parent === e.id).map(summary),
			blocks: all.filter((c) => c.blocked_by.includes(e.id)).map(summary),
			fog: fogFor(String(workspace)).filter((f) => f.entry === e.id),
			deleted_links: []
		};
	},
	human_note: ({ workspace, entry, version: n }) => {
		const e = find(String(workspace), String(entry));
		const index = n === undefined ? e.versions.length : Number(n);
		const { found } = versionOf(String(workspace), String(entry), index);
		return { entry: e.id, version: index, human_note: found.human_note };
	},
	history: ({ workspace, entry }) => {
		const e = find(String(workspace), String(entry));
		return {
			entry: e.id,
			versions: e.versions.map((ver, i) => ({
				version: i + 1,
				written_at: ver.written_at,
				session: ver.session,
				changed: ver.changed,
				reason: ver.reason,
				human_note_unchanged: false,
				...standing(String(workspace), e, i + 1)
			}))
		};
	},
	version: ({ workspace, entry, version: n }) => ({
		version: version(String(workspace), String(entry), Number(n))
	}),
	compare: ({ workspace, entry, from, to }) => {
		const a = version(String(workspace), String(entry), Number(from));
		const b = version(String(workspace), String(entry), Number(to));
		const fields = (['title', 'status', 'status_group', 'needs_human', 'deleted'] as const)
			.filter((field) => a.snapshot[field] !== b.snapshot[field])
			.map((field) => ({ field, before: a.snapshot[field], after: b.snapshot[field] }));
		const notes = versionOf(String(workspace), String(entry), Number(from)).found.human_note ?? '';
		const notesAfter =
			versionOf(String(workspace), String(entry), Number(to)).found.human_note ?? '';
		return {
			diff: {
				entry: a.entry,
				from: Number(from),
				to: Number(to),
				fields,
				body_diff: lineDiff(
					String(a.snapshot.body),
					String(b.snapshot.body),
					Number(from),
					Number(to)
				),
				human_note_diff: lineDiff(notes, notesAfter, Number(from), Number(to))
			}
		};
	},
	activity: ({ workspace, session, before }) =>
		activity(String(workspace), session as string | undefined, before as number | undefined),
	session_log: ({ workspace, session, before }) =>
		sessionLog(String(workspace), String(session), before as number | undefined),
	session_overview: ({ workspace, session, machine }) => {
		const overview = sessionOverview(String(workspace), String(session));
		// Another machine's copy says where the read came from.
		const card = workspaces.find((w) => w.name === workspace && w.machine?.id === machine);
		return machine && card?.machine
			? {
					...overview,
					held_on: { machine: card.machine, as_of: card.as_of ?? null, stopped: null }
				}
			: overview;
	},
	harnesses: () => ({ harnesses: fixtureHarnesses }),
	machine_instructions: () => ({
		...grouped([...instructions, ...(fixtureRemovedMachine ? removedMachineInstructions : [])]),
		this_machine: thisMachine
	}),
	workspace_instructions: ({ workspace }) => {
		list(String(workspace));
		return {
			instructions:
				workspace === 'orc-notes' ? instructions.filter((i) => i.layer === 'workspace') : [],
			workflows
		};
	},
	build_reference: ({ target }) => ({ reference: buildReference(target as ReferenceTarget) }),
	resolve_reference: ({ reference }) => {
		const text = String(reference);
		const { route } = resolveReference(text);
		// This machine's orc-notes opened, and Omarchy has one too
		// (sync-service FR-027, FR-030).
		const workspace = text.match(/^orcnotes:\/\/([a-z0-9-]+)(.*)$/);
		if (workspace?.[1] !== 'orc-notes') return { route, notice: null, elsewhere: [] };
		const theirs = `orcnotes://${omarchyMachine.name}@orc-notes${workspace[2]}`;
		return {
			route,
			notice: `'orc-notes' opened this machine's own; ${omarchyMachine.name} has one too: ${theirs}`,
			elsewhere: [{ machine: omarchyMachine, reference: theirs }]
		};
	},
	// The core's own text for the default repository and session, which a
	// Rust test keeps equal to the core (FR-046).
	setup_prompt: ({ options }) => {
		const o = options as SetupOptions;
		const prompts = setupPrompts as Record<string, string>;
		const rule = o.repository_rule ? '+rule' : '';
		const prompt = prompts[`${o.harness}${rule}`];
		if (prompt) return { prompt };
		// Another harness: the core's sample for pi-agent, renamed (FR-028).
		// Each refusal names the option it refuses, as the core's do.
		if (!/^[a-z0-9]+(-[a-z0-9]+)*$/.test(o.harness))
			throw new Refusal(
				'INVALID_NAME',
				`'${o.harness}' isn't a valid harness ID: use lowercase letters and digits joined by single hyphens, at most 64 characters`,
				{ field: 'harness' }
			);
		if (!o.harness_name)
			throw new Refusal('HARNESS_UNKNOWN', `'${o.harness}' isn't a harness Orc Notes builds in`, {
				field: 'harness_name'
			});
		const builtIn = fixtureHarnesses.find(
			(h) => h.built_in && h.name.toLowerCase() === o.harness_name!.toLowerCase()
		);
		if (builtIn)
			throw new Refusal(
				'HARNESS_EXISTS',
				`${builtIn.name} is the built-in harness ${builtIn.id}'s name; choose it above, or give ${o.harness} another name`,
				{ field: 'harness_name' }
			);
		return {
			prompt: prompts[`pi-agent${rule}`]
				.replaceAll('pi-agent', o.harness)
				.replaceAll('Pi Agent', o.harness_name)
		};
	},
	app_versions: () => ({
		app: { version: APP_VERSION },
		cli: { found: true, version: APP_VERSION, path: '~/.local/bin/orcnotes', matches: true },
		skills: [{ ...skill }],
		skill: { version: APP_VERSION, content: SKILL_HASH, acknowledged: skill.copy === 'current' },
		project_copies: [
			{
				workspace: 'skills',
				path: '~/dev/skills/.claude/skills/orcnotes/SKILL.md',
				copy: 'outdated' as const
			}
		],
		about: {
			license: 'MIT',
			repository: 'https://github.com/Hexsis-LLC/orc-notes',
			data_dir: '~/Library/Application Support/com.hexsis.orcnotes'
		},
		mismatch: skill.installed && skill.version !== APP_VERSION
	}),
	skill_install: () =>
		Object.assign(skill, {
			installed: true,
			version: APP_VERSION,
			content: SKILL_HASH,
			copy: 'current'
		}),
	skill_update: () =>
		Object.assign(skill, {
			installed: true,
			version: APP_VERSION,
			content: SKILL_HASH,
			copy: 'current'
		}),
	skill_remove: () =>
		Object.assign(skill, { installed: false, version: null, content: null, copy: 'missing' }),
	update_status: () => updateStatus(),
	set_update_check: ({ enabled }) => {
		updateSettings.check_for_updates = Boolean(enabled);
		return updateStatus();
	},
	check_for_updates: async () => {
		if (!updateSettings.check_for_updates)
			return { check: { outcome: 'off' }, status: updateStatus() };
		await new Promise((done) => setTimeout(done, fixtureCheckMs));
		updateSettings.last_checked_at = new Date().toISOString();
		updateSettings.latest_release ??= APP_VERSION;
		const status = updateStatus();
		return { check: { outcome: 'checked', availability: status.availability }, status };
	},
	install_update: () => ({ installed: null }),
	restart_app: () => null,
	reveal_data_folder: () => null,
	data_move_record: () => null,
	platform: () => ({ platform: fixturePlatform }),
	quit_app: () => null,
	close_behaviour: () => ({ ...closeSettings }),
	set_close_behaviour: ({ on_close }) => {
		closeSettings.on_close = on_close as CloseBehaviour;
		return { ...closeSettings };
	},
	answer_close: ({ choice, remember }) => {
		if (remember) closeSettings.on_close = choice as CloseBehaviour;
		return null;
	},
	// A machine that isn't connected to a sync service, unless asked for one
	// whose copy of another stopped.
	sync_status: () =>
		fixtureSyncConflicts
			? connectedConflicts
			: fixtureSyncStopped
				? connectedStopped
				: {
						connected: false,
						connection: null,
						last_disconnect: null,
						stream: { state: 'off' },
						machines: [],
						service_version: null,
						skew_seconds: null,
						stopped: [],
						update_required: null,
						conflicts: [],
						stopped_workspaces: [],
						to_share: [],
						to_share_machine: { instructions: [], friction_policies: [] },
						to_renumber: [],
						renumbered: []
					},
	// Omarchy's copy, whose orc-notes the workspaces list holds, and the
	// MacBook Pro's stopped one when asked (sync-service FR-030).
	other_machines: () => ({
		machines: [
			{
				id: omarchyMachine.id,
				name: omarchyMachine.name,
				slot: 2,
				status: 'live',
				stopped: null,
				// Its own, as the core reads them from its copy: global, machine,
				// and harness, each naming the machine in its reference.
				instructions: grouped(
					instructions
						.filter((i) => i.owner?.id === omarchyMachine.id)
						.map((i) => ({
							...i,
							reference: i.reference.replace('orcnotes:///', 'orcnotes://Omarchy@/')
						}))
				),
				friction_policies: []
			},
			...(fixtureSyncStopped
				? [
						{
							id: 'mbp',
							name: 'MacBook Pro',
							slot: 1,
							status: 'live',
							stopped: stoppedCopy,
							instructions: { global: [], harness: [] },
							friction_policies: []
						}
					]
				: [])
		],
		this_machine: thisMachine
	}),
	sync_connect: ({ url, token, abandon_deletes }) => {
		if (usedTokens.has(String(token)))
			throw new Refusal('SYNC_TOKEN_INVALID', 'That connect token was used already.', null);
		usedTokens.add(String(token));
		if (fixtureDeletesUnsent && (abandon_deletes as string[] | undefined)?.length !== 1)
			throw deletesUnsent(`connecting to ${url}, another service,`);
		return handlers.sync_status({});
	},
	sync_disconnect: ({ abandon_deletes }) => {
		if (fixtureDeletesUnsent && (abandon_deletes as string[] | undefined)?.length !== 1)
			throw deletesUnsent('disconnecting a connection the service removed, which leaves sync,');
		return handlers.sync_status({});
	},
	sync_now: () => ({
		sent: 0,
		received: 0,
		applied: 0,
		waiting: 0,
		seq: 0,
		stopped: [],
		retrying: [],
		ignored: [],
		rebuilt: false,
		resent: 0,
		summary: 'Sent 0 and received 0 operations.'
	}),
	'plugin:clipboard-manager|write_text': () => null
};

/**
 * Answers the app's commands from the sample data. `onCall` hears each
 * command and its arguments first, for tests that check what a view calls.
 */
/** The fixture workspaces renamed this run: each former name and its name now. */
const formerNames = new Map<string, string>();

/**
 * Renames the fixture workspace `from` to `to`, as an agent's rename would
 * (workspace-rename FR-018): its card, its entries, fog, and log take the
 * new name, and every command naming `from` is refused with
 * WORKSPACE_RENAMED. Returns a function that puts it back.
 */
export function renameFixtureWorkspace(from: string, to: string): () => void {
	// This machine's card: another machine's of the same name keeps its own.
	const card = workspaces.find((w) => w.name === from && !w.read_only);
	if (!card) throw new Error(`no fixture workspace ${from}`);
	const before = { ...card };
	const keyed = [entries, fog, logLines] as Record<string, unknown>[];
	Object.assign(card, {
		name: to,
		reference: `orcnotes://${to}`,
		former_names: [...card.former_names, from]
	});
	for (const map of keyed) {
		if (from in map) {
			map[to] = map[from];
			delete map[from];
		}
	}
	formerNames.set(from, to);
	return () => {
		Object.assign(card, before);
		for (const map of keyed) {
			if (to in map) {
				map[from] = map[to];
				delete map[to];
			}
		}
		formerNames.delete(from);
	};
}

/** The fixture workspaces deleted this run, by name, with when. */
const deletedNames = new Map<string, string>();

/**
 * Deletes this machine's fixture workspace `name`, as the CLI in another
 * process would (workspace-delete FR-020): its card goes, and every command
 * naming it is refused with WORKSPACE_DELETED. Returns a function that puts
 * it back.
 */
export function deleteFixtureWorkspace(name: string): () => void {
	const at = workspaces.findIndex((w) => w.name === name && !w.read_only);
	if (at < 0) throw new Error(`no fixture workspace ${name}`);
	const [card] = workspaces.splice(at, 1);
	deletedNames.set(name, new Date().toISOString());
	return () => {
		workspaces.splice(at, 0, card);
		deletedNames.delete(name);
	};
}

/** Runs `read` as a read of `machine`'s copy. */
function onMachine<T>(machine: string | null, read: () => T): T {
	const before = reading;
	reading = machine;
	try {
		return read();
	} finally {
		reading = before;
	}
}

export function installFixtures(onCall?: (command: string, args: Args) => void): void {
	// What the layout tests and the screenshots ask of the fixtures from the
	// page, which can't reach this module itself.
	(window as unknown as { __fixtures: unknown }).__fixtures = { requestClose };
	// Omarchy's copy holds its own orc-notes, from the sample data.
	copies[omarchyMachine.id] ??= { 'orc-notes': omarchyEntries };
	mockIPC(
		(command, payload) => {
			onCall?.(command, (payload ?? {}) as Args);
			const named = (payload as Args | undefined)?.workspace;
			const machine = (payload as Args | undefined)?.machine;
			// A rename of this machine's workspace leaves another machine's of
			// the same name as it was.
			const now =
				typeof named === 'string' && typeof machine !== 'string'
					? formerNames.get(named)
					: undefined;
			if (typeof named === 'string' && typeof machine !== 'string' && deletedNames.has(named)) {
				throw {
					code: 'WORKSPACE_DELETED',
					message: `The user deleted the workspace '${named}' on 2026-12-08.`,
					details: { workspace: named, deleted_at: '2026-12-08T10:00:00.000Z' }
				};
			}
			if (now) {
				throw {
					code: 'WORKSPACE_RENAMED',
					message: `The workspace '${String(named)}' is now named '${now}'.`,
					details: { workspace: named, now, renamed_at: '2026-12-04T10:00:00.000Z' }
				};
			}
			if (fixtureDatabase === 'missing' && readsDatabase.has(command))
				throw {
					code: 'DATABASE_MISSING',
					message: `No Orc Notes database is at ${databasePath} yet; the CLI creates it: run \`orcnotes skills install\`, then \`orcnotes skills ack\` once the agent has read the skill, then \`orcnotes init\` in a repository.`,
					details: null
				};
			// A fresh install holds no other machine's copy either.
			if (fixtureDatabase === 'missing' && command === 'other_machines') return { machines: [] };
			const handler = handlers[command];
			if (!handler)
				throw {
					code: 'NOT_BUILT',
					message: `${command} isn't in the dev fixtures.`,
					details: null
				};
			try {
				return onMachine(typeof machine === 'string' ? machine : null, () =>
					handler((payload ?? {}) as Args)
				);
			} catch (reason) {
				if (reason instanceof Refusal)
					throw { code: reason.code, message: reason.message, details: reason.details };
				throw reason;
			}
		},
		{ shouldMockEvents: true }
	);
}
