// Invented sample data for the dev-only fixture backend, shaped exactly as
// the command contract (docs/design/desktop-app.md) and src/lib/api/types.ts
// define, so swapping in the real commands changes no view code.
import type {
	FogItem,
	Instruction,
	Location,
	LogLine,
	MachinePlace,
	Session,
	StoppedWorkspace,
	SyncConflict,
	Workflow,
	WorkspaceCard
} from '../types';

export const minutesAgo = (m: number) => new Date(Date.now() - m * 60_000).toISOString();

const repository = (path: string): Location => ({ path, kind: 'repository' });

// This machine, connected as the MacBook Pro, and the other two machines it
// holds copies of.
const mac = { id: '0193a1b2-0000-7000-8000-00000000000a', name: 'MacBook Pro', slot: 1 };
const omarchy = { id: '0193a1b2-0000-7000-8000-00000000000b', name: 'Omarchy', slot: 2 };
const buildBox = { id: '0193a1b2-0000-7000-8000-00000000000c', name: 'Build box', slot: 3 };

/** The card's row for this machine, which holds the workspace. */
const here = (workspace: string, location: Location | null): MachinePlace => ({
	machine: mac,
	this: true,
	home: true,
	relation: 'home',
	status: null,
	last_seen: null,
	workspace,
	location
});

export const workspaces: WorkspaceCard[] = [
	{
		name: 'orc-notes',
		repo_root: '~/dev/hexsis/internal/orc_notes',
		created_at: minutesAgo(4000),
		last_activity_at: minutesAgo(23),
		open_sessions: 1,
		waiting_on_human: 2,
		reference: 'orcnotes://orc-notes',
		location: repository('~/dev/hexsis/internal/orc_notes'),
		machines: [
			here('orc-notes', repository('~/dev/hexsis/internal/orc_notes')),
			{
				machine: buildBox,
				this: false,
				home: false,
				relation: 'same_repository',
				status: 'seen',
				last_seen: minutesAgo(190),
				workspace: 'orc-notes',
				location: null
			},
			{
				machine: omarchy,
				this: false,
				home: false,
				relation: 'same_repository',
				status: 'live',
				last_seen: minutesAgo(0),
				workspace: 'orc-notes',
				location: repository('~/code/orc-notes')
			}
		],
		former_names: []
	},
	{
		name: 'skills',
		repo_root: '~/dev/exaby73/skills',
		created_at: minutesAgo(9000),
		last_activity_at: minutesAgo(82),
		open_sessions: 1,
		waiting_on_human: 1,
		reference: 'orcnotes://skills',
		location: repository('~/dev/exaby73/skills'),
		machines: [here('skills', repository('~/dev/exaby73/skills'))],
		former_names: []
	},
	{
		name: 'reading-list',
		repo_root: null,
		created_at: minutesAgo(12000),
		last_activity_at: minutesAgo(2900),
		open_sessions: 2,
		waiting_on_human: 0,
		reference: 'orcnotes://reading-list',
		location: { path: '~/Documents/reading-list', kind: 'folder' },
		machines: [here('reading-list', { path: '~/Documents/reading-list', kind: 'folder' })],
		former_names: []
	},
	{
		name: 'hexsis-site',
		repo_root: '~/dev/hexsis/site',
		created_at: minutesAgo(20000),
		last_activity_at: null,
		open_sessions: 0,
		waiting_on_human: 0,
		reference: 'orcnotes://hexsis-site',
		location: repository('~/dev/hexsis/site'),
		machines: [here('hexsis-site', repository('~/dev/hexsis/site'))],
		former_names: []
	},
	{
		name: 'security-pack',
		repo_root: null,
		created_at: minutesAgo(30000),
		last_activity_at: null,
		open_sessions: 0,
		waiting_on_human: 0,
		reference: 'orcnotes://security-pack',
		location: null,
		machines: [here('security-pack', null)],
		former_names: []
	},
	// Omarchy's orc-notes, read from its copy here (sync-service FR-030): the
	// same name as this machine's, so its key and reference name Omarchy.
	{
		name: 'orc-notes',
		repo_root: null,
		created_at: minutesAgo(3500),
		last_activity_at: minutesAgo(4),
		open_sessions: 1,
		waiting_on_human: 1,
		reference: 'orcnotes://Omarchy@orc-notes',
		former_names: [],
		location: repository('~/code/orc-notes'),
		machines: [
			{
				machine: omarchy,
				this: false,
				home: true,
				relation: 'home',
				status: 'live',
				last_seen: minutesAgo(0),
				workspace: 'orc-notes',
				location: repository('~/code/orc-notes')
			}
		],
		sessions: [
			{ name: 'orchestrator', harness: 'pi', machine: { id: omarchy.id, name: omarchy.name } }
		],
		machine: { id: omarchy.id, name: omarchy.name },
		read_only: true,
		as_of: minutesAgo(1),
		stopped: null
	}
];

/** Omarchy, whose read-only copy the fixtures hold (sync-service FR-030). */
export const omarchyMachine = { id: omarchy.id, name: omarchy.name };

export const sessions: Session[] = [
	{
		name: 'orchestrator',
		harness: 't3-code',
		state: 'open',
		created_at: minutesAgo(3000),
		last_activity_at: minutesAgo(23),
		closed_at: null,
		unfinished_count: 11,
		fog_count: 2
	},
	{
		name: 'poc-build',
		harness: 'claude-code',
		state: 'closed',
		created_at: minutesAgo(6000),
		last_activity_at: minutesAgo(5000),
		closed_at: minutesAgo(5000),
		unfinished_count: 0,
		fog_count: 0
	}
];

export const workflows: Workflow[] = [
	{
		name: 'work',
		statuses: [
			{ name: 'todo', group: 'todo', needs_human: false },
			{ name: 'doing', group: 'in_progress', needs_human: false },
			{ name: 'review', group: 'waiting', needs_human: false },
			{ name: 'needs-human', group: 'waiting', needs_human: true },
			{ name: 'done', group: 'done', needs_human: false },
			{ name: 'dropped', group: 'done', needs_human: false }
		],
		transitions: [
			{ from: 'todo', to: 'doing' },
			{ from: 'doing', to: 'review' },
			{ from: 'doing', to: 'needs-human' },
			{ from: 'review', to: 'done' },
			{ from: 'needs-human', to: 'doing' },
			{ from: null, to: 'dropped' }
		]
	},
	{
		name: 'question',
		statuses: [
			{ name: 'open', group: 'todo', needs_human: false },
			{ name: 'asked', group: 'waiting', needs_human: true },
			{ name: 'answered', group: 'done', needs_human: false }
		],
		transitions: [
			{ from: 'open', to: 'asked' },
			{ from: 'asked', to: 'answered' }
		]
	}
];

/** One entry as the fixtures keep it: its current state and its versions. */
export type FixtureEntry = {
	id: string;
	title: string;
	workflow: string;
	status: string;
	session: string;
	parent: string | null;
	blocked_by: string[];
	related_to: string[];
	created_at: string;
	deleted: boolean;
	/** When it is parked until (wake-triggers-deadlines FR-001). */
	revisit_at?: string;
	/** The ID of the entry it is parked until finishes (FR-011). */
	wake_on?: string;
	park_reason?: string;
	/** When the real world needs it by (FR-012). */
	deadline_at?: string;
	/** Oldest first; the last is the current version. */
	versions: {
		written_at: string;
		session: string;
		changed: string[];
		reason: string | null;
		body: string;
		human_note: string | null;
		status: string;
		title: string;
		/** False while the sync service may still renumber it (sync-service FR-019). */
		final?: boolean;
	}[];
};

const v = (
	minutes: number,
	changed: string[],
	body: string,
	status: string,
	title: string,
	human_note: string | null = null,
	reason: string | null = null
) => ({
	written_at: minutesAgo(minutes),
	session: 'orchestrator',
	changed,
	reason,
	body,
	human_note,
	status,
	title
});

const entry = (
	e: Omit<FixtureEntry, 'session' | 'parent' | 'blocked_by' | 'related_to' | 'deleted'> &
		Partial<FixtureEntry>
): FixtureEntry => ({
	session: 'orchestrator',
	parent: null,
	blocked_by: [],
	related_to: [],
	deleted: false,
	...e
});

const designNote = `## What this is

Three looks for the same desktop app screens are ready as prototypes: quiet neutral, soft depth, and vivid accent. Each shows the workspace list, an entry, and Waiting on you.

## What I need from you

Pick one of the three designs.

## Why it needs you

The look is your decision, and the build waits for it.

## Options

1. **A, quiet neutral:** one accent colour, used only for what needs you.
2. **B, soft depth:** layered surfaces with soft shadows.
3. **C, vivid accent:** a bold accent across headers and controls.

## My recommendation

A. It shows what needs you with one colour, and it stays readable in long lists.

## How to answer

Tell me the letter in the orchestrator's chat, for example \`A\`.`;

const logNote = `## What this is

A session log is the orchestrator's journal for one session: what it started, decided, and handed off.

## What I need from you

Decide whether the desktop app shows each session's log.

## Why it needs you

It adds a view to the app, so it changes what the app shows.

## Options

1. Show it on each session, as a Log tab.
2. Show it nowhere; logs stay in the CLI.

## My recommendation

Option 1, newest first and read-only.

## How to answer

Reply \`1\` or \`2\` in the orchestrator's chat.`;

const skillNote = `## What this is

The orchestrate skill is rewritten to delegate every build and review with a self-contained brief.

## What I need from you

Read the new orchestrate skill and say if it can ship.

## Why it needs you

The skill sets how agents work for you, so you approve its wording.

## Options

1. Ship it as written.
2. Ask for changes first.

## My recommendation

Option 1. The review found nothing left to fix.

## How to answer

Say \`ship\` or list your changes in the skills-refresh chat.`;

export const entries: Record<string, FixtureEntry[]> = {
	'orc-notes': [
		entry({
			id: 'e4',
			title: 'Desktop app track (Tauri + SvelteKit, read-only)',
			workflow: 'work',
			status: 'doing',
			created_at: minutesAgo(2900),
			versions: [
				v(
					2900,
					['created'],
					'Build the desktop app as a read-only view.\n\n- [x] Phase 1\n- [ ] Phase 2',
					'todo',
					'Desktop app track (Tauri + SvelteKit, read-only)'
				),
				v(
					400,
					['status'],
					'Build the desktop app as a read-only view.\n\n- [x] Phase 1\n- [ ] Phase 2',
					'doing',
					'Desktop app track (Tauri + SvelteKit, read-only)'
				)
			]
		}),
		entry({
			id: 'e9',
			title: 'Scaffold the desktop app',
			workflow: 'work',
			status: 'done',
			parent: 'e4',
			created_at: minutesAgo(2800),
			// Finished after its deadline: missed.
			deadline_at: minutesAgo(600),
			versions: [
				v(2800, ['created'], 'Scaffold `apps/desktop`.', 'todo', 'Scaffold the desktop app'),
				v(300, ['status'], 'Scaffold `apps/desktop`.', 'done', 'Scaffold the desktop app')
			]
		}),
		entry({
			id: 'e61',
			title: 'Native traffic lights',
			workflow: 'work',
			status: 'doing',
			parent: 'e12',
			created_at: minutesAgo(200),
			versions: [
				v(
					200,
					['created'],
					'Let macOS place the window controls.',
					'doing',
					'Native traffic lights'
				)
			]
		}),
		entry({
			id: 'e62',
			title: 'Measure the toolbar band',
			workflow: 'work',
			status: 'todo',
			parent: 'e61',
			created_at: minutesAgo(150),
			versions: [
				v(150, ['created'], 'Check the band is 52 pt.', 'todo', 'Measure the toolbar band')
			]
		}),
		entry({
			id: 'e12',
			title: 'Build the front-end foundation',
			workflow: 'work',
			status: 'doing',
			parent: 'e4',
			blocked_by: ['e9'],
			created_at: minutesAgo(2700),
			versions: [
				v(
					2700,
					['created'],
					'Tokens, client, navigation, and the shell.',
					'todo',
					'Build the front-end foundation'
				),
				v(
					120,
					['status', 'body'],
					'Tokens, client, navigation, and the shell.\n\nThe owner approved the look.',
					'doing',
					'Build the front-end foundation'
				)
			]
		}),
		entry({
			id: 'e13',
			title: 'Build the list, Kanban, and filters',
			workflow: 'work',
			status: 'todo',
			parent: 'e4',
			blocked_by: ['e12'],
			created_at: minutesAgo(2600),
			// Parked until a time or until e12 finishes, with a near deadline.
			revisit_at: minutesAgo(-3 * 1440),
			wake_on: 'e12',
			park_reason: 'Starts once the front-end foundation lands.',
			deadline_at: minutesAgo(-30 * 60),
			versions: [
				v(
					2600,
					['created'],
					'Phase 5 of the desktop app.',
					'todo',
					'Build the list, Kanban, and filters'
				)
			]
		}),
		entry({
			id: 'e14',
			title: 'Build the map',
			workflow: 'work',
			status: 'todo',
			parent: 'e4',
			blocked_by: ['e12'],
			created_at: minutesAgo(2600),
			// Parked until a time only, with a deadline further off.
			revisit_at: minutesAgo(-2 * 1440 - 120),
			deadline_at: minutesAgo(-9 * 1440),
			versions: [v(2600, ['created'], 'Phase 6 of the desktop app.', 'todo', 'Build the map')]
		}),
		entry({
			id: 'e15',
			title: 'Harden and hand off the desktop app',
			workflow: 'work',
			status: 'todo',
			parent: 'e4',
			blocked_by: ['e13', 'e14'],
			// Parked until e12 finishes alone, with no reason.
			wake_on: 'e12',
			created_at: minutesAgo(2600),
			versions: [
				v(
					2600,
					['created'],
					'Phase 9 of the desktop app.',
					'todo',
					'Harden and hand off the desktop app'
				)
			]
		}),
		entry({
			id: 'e17',
			title: 'Propose logging the orchestrate skill in Orc Notes',
			workflow: 'work',
			status: 'todo',
			blocked_by: ['e20'],
			created_at: minutesAgo(64),
			versions: [
				v(
					64,
					['created'],
					'After the session log ships, update exaby73/skills.',
					'todo',
					'Propose logging the orchestrate skill in Orc Notes'
				)
			]
		}),
		entry({
			id: 'e20',
			title: 'Strict CLI track',
			workflow: 'work',
			status: 'doing',
			created_at: minutesAgo(2000),
			versions: [
				v(2000, ['created'], 'Make the CLI strict for agents (#26).', 'todo', 'Strict CLI track'),
				v(900, ['status'], 'Make the CLI strict for agents (#26).', 'doing', 'Strict CLI track')
			]
		}),
		entry({
			id: 'e21',
			title: 'Review strict-cli Phase 3',
			workflow: 'work',
			status: 'review',
			parent: 'e20',
			created_at: minutesAgo(800),
			versions: [
				v(
					800,
					['created'],
					'A separate agent reviews Phase 3.',
					'todo',
					'Review strict-cli Phase 3'
				),
				v(
					48,
					['status'],
					'A separate agent reviews Phase 3.',
					'review',
					'Review strict-cli Phase 3'
				)
			]
		}),
		entry({
			id: 'e23',
			title: 'Decide whether the app shows each session log',
			workflow: 'question',
			status: 'asked',
			related_to: ['e4'],
			created_at: minutesAgo(300),
			// Waiting on you past its deadline.
			deadline_at: minutesAgo(25 * 60),
			versions: [
				v(
					300,
					['created'],
					'The plan needs this before the design pause.\n\nSee `orcnotes://orc-notes/entry/e4`.',
					'open',
					'Decide whether the app shows each session log'
				),
				v(
					95,
					['status', 'human_note'],
					'The plan needs this before the design pause.\n\nSee `orcnotes://orc-notes/entry/e4`.',
					'asked',
					'Decide whether the app shows each session log',
					logNote
				)
			]
		}),
		entry({
			id: 'e26',
			title: 'Tell the owner how to run the app locally',
			workflow: 'work',
			status: 'review',
			parent: 'e4',
			created_at: minutesAgo(400),
			versions: [
				v(
					400,
					['created'],
					'Exact run steps for `task app:dev`.',
					'todo',
					'Tell the owner how to run the app locally'
				),
				v(
					45,
					['status'],
					'Exact run steps for `task app:dev`.',
					'review',
					'Tell the owner how to run the app locally'
				)
			]
		}),
		entry({
			id: 'e28',
			title: 'Switch my own orcnotes install to task install',
			workflow: 'work',
			status: 'todo',
			blocked_by: ['e31'],
			created_at: minutesAgo(39),
			versions: [
				v(
					39,
					['created'],
					'After #23 merges.',
					'todo',
					'Switch my own orcnotes install to task install'
				)
			]
		}),
		entry({
			id: 'e30',
			title: 'Pick the desktop app design treatment',
			workflow: 'question',
			status: 'asked',
			parent: 'e4',
			created_at: minutesAgo(200),
			// Waiting on you with a near deadline.
			deadline_at: minutesAgo(-300),
			versions: [
				v(
					200,
					['created'],
					'<script>alert(1)</script> Three prototype treatments are ready.\n\n| Treatment | Look |\n| --- | --- |\n| A | quiet neutral |\n| B | soft depth |\n| C | vivid accent |\n\nPrototypes: https://glasspage.ai/p/rdvg2g5pc5kd5zexfek4',
					'open',
					'Pick the desktop app design treatment'
				),
				v(
					23,
					['status', 'human_note'],
					'<script>alert(1)</script> Three prototype treatments are ready.\n\n| Treatment | Look |\n| --- | --- |\n| A | quiet neutral |\n| B | soft depth |\n| C | vivid accent |\n\nPrototypes: https://glasspage.ai/p/rdvg2g5pc5kd5zexfek4',
					'asked',
					'Pick the desktop app design treatment',
					designNote
				)
			]
		}),
		entry({
			id: 'e31',
			title: 'Merge PR #23 (asdf tooling)',
			workflow: 'work',
			status: 'done',
			created_at: minutesAgo(1500),
			// Finished before its deadline: met.
			deadline_at: minutesAgo(60),
			versions: [
				v(1500, ['created'], 'Merge after review.', 'todo', 'Merge PR #23 (asdf tooling)'),
				v(140, ['status'], 'Merge after review.', 'done', 'Merge PR #23 (asdf tooling)')
			]
		}),
		entry({
			id: 'e32',
			title: 'Try a hosted sync service',
			workflow: 'work',
			status: 'dropped',
			created_at: minutesAgo(1400),
			deleted: true,
			versions: [
				v(
					1400,
					['created'],
					'Out of scope: Orc Notes is offline.',
					'todo',
					'Try a hosted sync service'
				),
				v(
					1300,
					['status', 'deleted'],
					'Out of scope: Orc Notes is offline.',
					'dropped',
					'Try a hosted sync service',
					null,
					'offline-only decision'
				)
			]
		})
	],
	skills: [
		entry({
			id: 's9',
			title: 'Approve the orchestrate skill rewrite',
			workflow: 'work',
			status: 'needs-human',
			session: 'skills-refresh',
			created_at: minutesAgo(2950),
			// Waiting on you for two days, its note rewritten since.
			versions: [
				{
					...v(
						2950,
						['created', 'human_note'],
						'The rewrite is ready.',
						'needs-human',
						'Approve the orchestrate skill rewrite',
						skillNote
					),
					session: 'skills-refresh'
				},
				{
					...v(
						82,
						['human_note'],
						'The rewrite is ready.',
						'needs-human',
						'Approve the orchestrate skill rewrite',
						skillNote
					),
					session: 'skills-refresh'
				}
			]
		})
	],
	'reading-list': [],
	'hexsis-site': [],
	'security-pack': []
};

/**
 * Omarchy's own orc-notes, which its copy here holds (sync-service FR-030):
 * the same work as this machine's, but its question about session logs is
 * still open, so exactly one entry, e30, waits on you there, as its card
 * counts.
 */
export const omarchyEntries: FixtureEntry[] = entries['orc-notes'].map((e) =>
	e.id === 'e23'
		? { ...structuredClone(e), status: 'open', versions: structuredClone(e.versions.slice(0, 1)) }
		: structuredClone(e)
);

export const fog: Record<string, FogItem[]> = {
	'orc-notes': [
		{
			id: 'f1',
			title: 'Does the app need a menu bar extra?',
			session: 'orchestrator',
			entry: null,
			created_at: minutesAgo(700),
			updated_at: minutesAgo(700),
			resolution: null,
			resolved_at: null,
			reason: null,
			promoted_entry: null
		},
		{
			id: 'f2',
			title: 'How big does the map get on real data?',
			session: 'orchestrator',
			entry: 'e4',
			created_at: minutesAgo(500),
			updated_at: minutesAgo(500),
			resolution: null,
			resolved_at: null,
			reason: null,
			promoted_entry: null
		},
		{
			id: 'f3',
			title: 'Does the dogfood workspace need a migration?',
			session: 'orchestrator',
			entry: 'e4',
			created_at: minutesAgo(900),
			updated_at: minutesAgo(310),
			resolution: 'dismissed',
			resolved_at: minutesAgo(310),
			reason: 'The schema stayed at version 2.',
			promoted_entry: null
		},
		{
			id: 'f4',
			title: 'Which session should own the strict-cli review?',
			session: 'orchestrator',
			entry: null,
			created_at: minutesAgo(1000),
			updated_at: minutesAgo(800),
			resolution: 'promoted',
			resolved_at: minutesAgo(800),
			reason: null,
			promoted_entry: 'e21'
		}
	]
};

export const logLines: Record<string, LogLine[]> = {
	'orc-notes/orchestrator': Array.from({ length: 130 }, (_, i) => {
		const samples: [string, string[]][] = [
			['Owner picked treatment A, quiet neutral, for the desktop app.', ['e30']],
			['Approved the desktop-app revise under rule 4: a Log tab on each session.', ['e23']],
			["Asked the owner whether the app shows each session's log.", ['e23']],
			['Merged PR #23 (asdf tooling) after its review; pulled main.', ['e31']],
			[
				'Started Phase 1 of the desktop app track; Phases 2 and 3 wait for strict-cli.',
				['e4', 'e20']
			],
			['Dismissed fog f3: the schema stayed at version 2.', ['e4']],
			['Delegated the strict-cli Phase 3 review to a separate agent.', ['e21']],
			['Resumed the session after compaction.', []]
		];
		const [text, names] = samples[i % samples.length];
		return { row: 1000 - i, text, written_at: minutesAgo(23 + i * 17), entries: names };
	})
};

/** This machine, connected as the MacBook Pro (sync-service FR-036). */
export const thisMachine = { id: mac.id, name: mac.name };

const scope = (
	layer: Instruction['layer'],
	harness: string | null,
	machine: { id: string; name: string } | null = null
): Instruction['scope'] => ({ layer, harness, machine });

const omarchyRef = { id: omarchy.id, name: omarchy.name };

/** A machine the sync service no longer lists, once in slot 4. */
const macMini = { id: '0193a1b2-0000-7000-8000-00000000000d', name: 'Mac mini' };

// This machine's own, which apply on every machine unless kept to one, one
// kept to this machine and one to Omarchy, Omarchy's kept here from its copy,
// one of them kept to this machine, and the workspace's own (sync-service
// FR-032 to FR-036). A connected machine's global, harness, and machine
// instructions end in its slot followed by 0, as phase 5 numbers them: this
// machine's in 10, Omarchy's in 20.
export const instructions: Instruction[] = [
	{
		id: 'i10',
		layer: 'global',
		harness: null,
		cadence: 'start',
		text: 'Say which session you are in when you resume one.',
		reference: 'orcnotes:///instruction/i10',
		scope: scope('global', null),
		owner: thisMachine
	},
	{
		id: 'i110',
		layer: 'global',
		harness: null,
		cadence: 'close',
		text: 'Before you close a session, write one log line that says where it ended.',
		reference: 'orcnotes:///instruction/i110',
		scope: scope('global', null),
		owner: thisMachine
	},
	{
		id: 'i210',
		layer: 'machine',
		harness: null,
		cadence: 'start',
		text: 'Keep the Mac awake while a build runs.',
		reference: 'orcnotes:///instruction/i210',
		scope: scope('machine', null, thisMachine),
		owner: thisMachine
	},
	{
		id: 'i120',
		layer: 'global',
		harness: null,
		cadence: 'start',
		text: 'Pull before you start work in a checkout.',
		reference: 'orcnotes:///instruction/i120',
		scope: scope('global', null),
		owner: omarchyRef
	},
	{
		id: 'i310',
		layer: 'harness',
		harness: 't3-code',
		cadence: 'every:10',
		text: 'Unlink merged pull requests from the thread.',
		reference: 'orcnotes:///instruction/i310',
		scope: scope('harness', 't3-code'),
		owner: thisMachine
	},
	{
		id: 'i20',
		layer: 'harness',
		harness: 't3-code',
		cadence: 'start',
		text: 'Read the plan before you start.',
		reference: 'orcnotes:///instruction/i20',
		scope: scope('harness', 't3-code'),
		owner: omarchyRef
	},
	{
		id: 'i410',
		layer: 'harness',
		harness: 'claude-code',
		cadence: 'start',
		text: 'Run task setup before you start work in a checkout.',
		reference: 'orcnotes:///instruction/i410',
		scope: scope('harness', 'claude-code'),
		owner: thisMachine
	},
	{
		id: 'i510',
		layer: 'harness',
		harness: 'claude-code',
		cadence: 'start',
		text: 'Use the Arch package names when you install a tool.',
		reference: 'orcnotes:///instruction/i510',
		scope: scope('harness', 'claude-code', omarchyRef),
		owner: thisMachine
	},
	{
		id: 'i220',
		layer: 'harness',
		harness: 'codex',
		cadence: 'every:5',
		text: 'Run the Codex review before you push from this Mac.',
		reference: 'orcnotes:///instruction/i220',
		scope: scope('harness', 'codex', thisMachine),
		owner: omarchyRef
	},
	{
		id: 'i6',
		layer: 'workspace',
		harness: null,
		cadence: 'start',
		text: 'Deliver every change through Cadre, and read .cadre/workflow.md first.',
		reference: 'orcnotes://orc-notes/instruction/i6',
		scope: scope('workspace', null),
		owner: null
	},
	{
		id: 'i7',
		layer: 'workspace',
		harness: null,
		cadence: 'every:20',
		text: 'Run task check before you push.',
		reference: 'orcnotes://orc-notes/instruction/i7',
		scope: scope('workspace', null),
		owner: null
	}
];

/**
 * The Mac mini's instructions, kept here before the sync service stopped
 * listing it, so they don't apply here: only when a layout test or a dev URL
 * asks, with `?instructions=removed`.
 */
export const removedMachineInstructions: Instruction[] = [
	{
		id: 'i40',
		layer: 'global',
		harness: null,
		cadence: 'start',
		text: 'Close the lid only after the build ends.',
		reference: 'orcnotes:///instruction/i40',
		scope: scope('global', null),
		owner: macMini,
		not_applied: 'removed'
	},
	{
		id: 'i140',
		layer: 'harness',
		harness: 't3-code',
		cadence: 'start',
		text: 'Post the build log in the thread.',
		reference: 'orcnotes:///instruction/i140',
		scope: scope('harness', 't3-code'),
		owner: macMini,
		not_applied: 'removed'
	}
];

/**
 * The machines this machine's orc-notes is shared with when a test or a dev
 * URL asks, with `?shared=yes`; `?shared=many` adds two with long names
 * (sync-service FR-042).
 */
export const sharedMachines = [omarchyRef, { id: buildBox.id, name: buildBox.name }];
const workstation = {
	id: '0193a1b2-0000-7000-8000-00000000000e',
	name: 'Studio workstation under the desk'
};
export const manySharedMachines = [
	...sharedMachines,
	workstation,
	{ id: '0193a1b2-0000-7000-8000-00000000000f', name: 'ThinkPad X1 Carbon Gen 13' }
];

/** The other machines' sessions in the shared orc-notes. */
export const sharedSessions: Session[] = [
	{
		name: 'arch-release',
		harness: 'codex',
		state: 'open',
		created_at: minutesAgo(700),
		last_activity_at: minutesAgo(12),
		closed_at: null,
		unfinished_count: 3,
		fog_count: 0,
		machine: omarchyRef
	}
];
export const manySharedSessions: Session[] = [
	...sharedSessions,
	{
		name: 'quarterly-security-review-2026',
		harness: 'claude-code',
		state: 'open',
		created_at: minutesAgo(1900),
		last_activity_at: minutesAgo(31),
		closed_at: null,
		unfinished_count: 1,
		fog_count: 0,
		machine: workstation
	}
];

const packageNote = `## What this is

Orc Notes ships on Arch as one package. A second package without the desktop app would suit servers.

## What I need from you

Say whether Arch gets a second, CLI-only package.

## Why it needs you

A second package is one more thing to release every time.

## Options

1. Keep one package.
2. Add a CLI-only package.

## My recommendation

Option 1, until someone asks for the second.

## How to answer

Reply \`1\` or \`2\` in the arch-release chat.`;

/** What those sessions wrote there. */
export const sharedEntries: FixtureEntry[] = [
	entry({
		id: 'e33',
		title: 'Check the release on Arch Linux',
		workflow: 'work',
		status: 'doing',
		session: 'arch-release',
		created_at: minutesAgo(690),
		versions: [
			{
				...v(690, ['created'], 'Install it from the AUR.', 'todo', 'Check the release on Arch'),
				session: 'arch-release'
			},
			{
				...v(
					41,
					['status', 'title'],
					'Install it from the AUR.',
					'doing',
					'Check the release on Arch Linux'
				),
				session: 'arch-release'
			}
		]
	}),
	entry({
		id: 'e34',
		title: 'Decide whether Arch gets a CLI-only package',
		workflow: 'question',
		status: 'asked',
		session: 'arch-release',
		parent: 'e33',
		created_at: minutesAgo(120),
		versions: [
			{
				...v(
					120,
					['created', 'human_note'],
					'The AUR has one package today.',
					'asked',
					'Decide whether Arch gets a CLI-only package',
					packageNote
				),
				session: 'arch-release'
			}
		]
	}),
	entry({
		id: 'e35',
		title: 'Time a cold start on the slow disk',
		workflow: 'work',
		status: 'todo',
		session: 'arch-release',
		parent: 'e4',
		created_at: minutesAgo(12),
		versions: [
			{
				...v(
					12,
					['created'],
					'Three runs, then the median.',
					'todo',
					'Time a cold start on the slow disk'
				),
				session: 'arch-release'
			}
		]
	})
];
export const manySharedEntries: FixtureEntry[] = [
	...sharedEntries,
	entry({
		id: 'e36',
		title: "Review who can read the sync service's backups before the security review starts",
		workflow: 'work',
		status: 'review',
		session: 'quarterly-security-review-2026',
		created_at: minutesAgo(1900),
		versions: [
			{
				...v(
					1900,
					['created'],
					'List every account with access.',
					'review',
					"Review who can read the sync service's backups before the security review starts"
				),
				session: 'quarterly-security-review-2026'
			}
		]
	})
];

/**
 * This machine's versions the sync service hasn't numbered yet, as
 * `<entry>/<version>`: they're the ones not final.
 */
export const unfinalVersions = new Set(['e12/2', 'e28/1', 'e30/2']);

/** Every kind of sync conflict this machine can hold, for `?sync=conflicts` (sync-service FR-042). */
export const syncConflicts: SyncConflict[] = (
	[
		{
			id: 'sc412',
			session: 'orchestrator',
			here: true,
			kind: 'entry.status',
			code: 'STATUS_NOT_FOUND',
			message: "the status 'review' of the workflow 'work', which was merged into 'doing'",
			drop_only: true,
			raised_at: minutesAgo(18)
		},
		{
			id: 'sc398',
			session: 'arch-release',
			machine: 'Omarchy',
			kind: 'entry.status',
			code: 'TRANSITION_NOT_ALLOWED',
			message: "'e33' can't go from 'done' to 'doing' in the workflow 'work'",
			raised_at: minutesAgo(64)
		},
		{
			id: null,
			session: 'poc-build',
			here: true,
			kind: 'session.start',
			code: 'SESSION_EXISTS',
			message:
				"another machine's session holds the name 'poc-build', and names are unique regardless of case, deleted sessions included, so this start never applies",
			drop_only: true,
			raised_at: minutesAgo(95)
		},
		{
			id: 'sc377',
			session: null,
			machine: 'Build box',
			kind: 'workspace.snapshot',
			code: 'WORKSPACE_SHARED_FIRST',
			message:
				"the workspace 'orc-notes' was shared first by MacBook Pro, and this later share holds changes it doesn't",
			raised_at: minutesAgo(210)
		},
		{
			id: 'sc355',
			session: 'orchestrator',
			here: true,
			kind: 'entry.add',
			code: 'WORKFLOW_NOT_FOUND',
			message: "the workflow 'triage', which was deleted",
			drop_only: true,
			raised_at: minutesAgo(400)
		},
		{
			id: 'sc341',
			session: 'orchestrator',
			here: true,
			kind: 'entry.edit',
			code: 'SESSION_ON_OTHER_MACHINE',
			message: "the session 'orchestrator' runs on Omarchy now",
			drop_only: true,
			raised_at: minutesAgo(1500)
		},
		{
			id: null,
			session: 'orchestrator',
			kind: 'entry.edit',
			code: 'ENTRY_NOT_FOUND',
			message: "no entry 'e19' in this workspace",
			raised_at: minutesAgo(20000),
			earlier_service: true
		}
	] satisfies (Partial<SyncConflict> & Pick<SyncConflict, 'kind' | 'code'>)[]
).map((conflict) => ({
	workspace: 'orc-notes',
	machine: 'MacBook Pro',
	here: false,
	drop_only: false,
	copy: null,
	earlier_identity: false,
	earlier_service: false,
	...conflict
}));

/** Two workspaces whose sync stopped here, for `?sync=conflicts` (sync-service FR-019). */
export const stoppedWorkspaces: StoppedWorkspace[] = [
	{
		workspace: 'orc-notes',
		gid: '0193a1b2-0000-7000-8000-0000000000f1',
		seq: 1841,
		op: '0193a1b2-0000-7000-8000-0000000000f2',
		why: "the undo log of the operation 0193a1b2-0000-7000-8000-0000000000f2 can't be read: missing row 4 of entry_versions",
		at: minutesAgo(26),
		command: "orcnotes sync rebuild orc-notes --reason '<why>'"
	},
	{
		workspace: 'customer-onboarding-automation-2026',
		gid: '0193a1b2-0000-7000-8000-0000000000f3',
		seq: 1790,
		op: '0193a1b2-0000-7000-8000-0000000000f4',
		why: "rewinding this machine's changes failed: FOREIGN KEY constraint failed",
		at: minutesAgo(300),
		command: "orcnotes sync rebuild customer-onboarding-automation-2026 --reason '<why>'"
	}
];
