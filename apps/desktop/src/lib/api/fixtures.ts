// Dev-only sample data, so `pnpm dev` in a plain browser shows the screens
// before the backend's commands exist. The root layout installs it only when
// import.meta.env.DEV is set and the page isn't inside Tauri, so it's never
// in a build. The data is invented, shaped like the owner's own workspace.
import { mockIPC } from '@tauri-apps/api/mocks';
import type { EntrySummary, Session, WorkspaceCard, Workflow } from './types';

const minutesAgo = (m: number) => new Date(Date.now() - m * 60_000).toISOString();

const workspaces: WorkspaceCard[] = [
	{
		name: 'or-notes',
		repo_root: '~/dev/hexsis/internal/or_notes',
		created_at: minutesAgo(4000),
		last_activity_at: minutesAgo(23),
		open_sessions: 1,
		waiting_on_human: 2,
		reference: 'ornotes://or-notes'
	},
	{
		name: 'skills',
		repo_root: '~/dev/exaby73/skills',
		created_at: minutesAgo(9000),
		last_activity_at: minutesAgo(82),
		open_sessions: 1,
		waiting_on_human: 1,
		reference: 'ornotes://skills'
	},
	{
		name: 'reading-list',
		repo_root: null,
		created_at: minutesAgo(12000),
		last_activity_at: minutesAgo(2900),
		open_sessions: 2,
		waiting_on_human: 0,
		reference: 'ornotes://reading-list'
	},
	{
		name: 'hexsis-site',
		repo_root: '~/dev/hexsis/site',
		created_at: minutesAgo(20000),
		last_activity_at: null,
		open_sessions: 0,
		waiting_on_human: 0,
		reference: 'ornotes://hexsis-site'
	}
];

const entry = (e: Partial<EntrySummary> & Pick<EntrySummary, 'id' | 'title'>): EntrySummary => ({
	workflow: 'work',
	status: 'needs-human',
	status_group: 'waiting',
	needs_human: true,
	session: 'orchestrator',
	parent: null,
	version: 3,
	updated_at: minutesAgo(30),
	deleted: false,
	has_human_note: true,
	...e
});

const waiting = [
	{
		workspace: 'or-notes',
		entries: [
			entry({
				id: 'e30',
				title: 'Pick the desktop app design treatment',
				workflow: 'question',
				status: 'asked',
				updated_at: minutesAgo(23)
			}),
			entry({
				id: 'e23',
				title: 'Decide whether the app shows each session log',
				workflow: 'question',
				status: 'asked',
				updated_at: minutesAgo(95)
			})
		]
	},
	{
		workspace: 'skills',
		entries: [
			entry({
				id: 's9',
				title: 'Approve the orchestrate skill rewrite',
				session: 'skills-refresh',
				updated_at: minutesAgo(82)
			})
		]
	}
];

const sessions: Session[] = [
	{
		name: 'orchestrator',
		harness: 't3-code',
		state: 'open',
		created_at: minutesAgo(3000),
		last_activity_at: minutesAgo(23),
		closed_at: null,
		unfinished_count: 13,
		fog_count: 1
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

const workflows: Workflow[] = [
	{
		name: 'work',
		statuses: [
			{ name: 'todo', group: 'todo', needs_human: false },
			{ name: 'doing', group: 'in_progress', needs_human: false },
			{ name: 'needs-human', group: 'waiting', needs_human: true },
			{ name: 'done', group: 'done', needs_human: false }
		],
		transitions: [
			{ from: 'todo', to: 'doing' },
			{ from: 'doing', to: 'needs-human' },
			{ from: 'doing', to: 'done' }
		]
	}
];

export function installFixtures(): void {
	mockIPC(
		(command, payload) => {
			const args = (payload ?? {}) as Record<string, unknown>;
			switch (command) {
				case 'database_status':
					return {
						state: 'ready',
						path: '~/Library/Application Support/com.exaby73.ornotes/ornotes.db',
						schema_version: 3,
						app_schema_version: 3
					};
				case 'workspaces':
					return { workspaces };
				case 'waiting_on_you':
					return { total: waiting.reduce((n, w) => n + w.entries.length, 0), workspaces: waiting };
				case 'workspace': {
					const found = workspaces.find((w) => w.name === args.workspace) ?? workspaces[0];
					return { workspace: found, sessions, workflows, reference: found.reference };
				}
				case 'build_reference':
					return { reference: `ornotes://${JSON.stringify(args.target)}` };
				case 'plugin:clipboard-manager|write_text':
					return null;
				default:
					throw {
						code: 'NOT_BUILT',
						message: `${command} isn't in the dev fixtures.`,
						details: null
					};
			}
		},
		{ shouldMockEvents: true }
	);
}
