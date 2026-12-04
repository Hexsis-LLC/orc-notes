import { invoke } from '@tauri-apps/api/core';
import { ApiError } from './errors';
import { moveViews } from '$lib/prefs/preferences.svelte';
import type {
	ActivityItem,
	Comparison,
	DatabaseStatus,
	EntryDetail,
	EntrySummary,
	Filter,
	FogItem,
	Instruction,
	LogLine,
	OtherMachine,
	SyncedNow,
	MapResult,
	MapScope,
	ReferenceTarget,
	Session,
	SetupOptions,
	AppVersions,
	DataMoveRecord,
	Platform,
	SkillStatus,
	MachineShare,
	Renumbered,
	SyncStatus,
	UpdateCheck,
	UpdateStatus,
	Version,
	Workflow,
	Workspace,
	WorkspaceCard
} from './types';

/**
 * Every command the app's backend registers, in the design doc's order. The
 * Rust side pins the same list (ADR 0007): an addition needs review against
 * the read-only boundary, so a test pins this one exactly too.
 */
export const commandNames = [
	'database_status',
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
	'machine_instructions',
	'workspace_instructions',
	'build_reference',
	'resolve_reference',
	'setup_prompt',
	'app_versions',
	'skill_install',
	'skill_update',
	'skill_remove',
	'update_status',
	'set_update_check',
	'check_for_updates',
	'install_update',
	'restart_app',
	'reveal_data_folder',
	'data_move_record',
	'platform',
	'quit_app',
	'sync_status',
	'sync_connect',
	'sync_disconnect',
	'other_machines',
	'sync_now'
] as const;

export type CommandName = (typeof commandNames)[number];

/** Who follows a workspace's rename when a command refuses its former name. */
let renameFollower: ((error: ApiError) => void) | null = null;

/**
 * Sets the one handler every command's `WORKSPACE_RENAMED` goes to
 * (workspace-rename FR-018), or none with null. The app's root layout sets
 * it, so the client stays free of navigation.
 */
export function setRenameFollower(follower: ((error: ApiError) => void) | null): void {
	renameFollower = follower;
}

async function call<T>(command: CommandName, args: Record<string, unknown> = {}): Promise<T> {
	let value: T;
	try {
		value = await invoke<T>(command, args);
	} catch (reason) {
		const error = ApiError.from(reason);
		if (error.code === 'WORKSPACE_RENAMED') renameFollower?.(error);
		throw error;
	}
	// A rename the app never met as a refusal still moves the view it
	// remembered for the workspace's former name (FR-019).
	if (command === 'workspaces') {
		moveViews((value as { workspaces?: WorkspaceCard[] }).workspaces ?? []);
	}
	return value;
}

export const api = {
	databaseStatus: () => call<DatabaseStatus>('database_status'),
	workspaces: () => call<{ workspaces: WorkspaceCard[] }>('workspaces'),
	waitingOnYou: () =>
		call<{ total: number; workspaces: { workspace: string; entries: EntrySummary[] }[] }>(
			'waiting_on_you'
		),
	workspace: (workspace: string) =>
		call<{ workspace: Workspace; sessions: Session[]; workflows: Workflow[]; reference: string }>(
			'workspace',
			{ workspace }
		),
	entries: (workspace: string, filter: Filter) =>
		call<{ entries: EntrySummary[]; fog: FogItem[] }>('entries', { workspace, filter }),
	map: (workspace: string, scope: MapScope) => call<MapResult>('map', { workspace, scope }),
	entry: (workspace: string, entry: string) =>
		call<{
			entry: EntryDetail;
			children: EntrySummary[];
			blocks: EntrySummary[];
			fog: FogItem[];
			deleted_links: string[];
		}>('entry', { workspace, entry }),
	humanNote: (workspace: string, entry: string, version?: number) =>
		call<{ entry: string; version: number; human_note: string | null }>('human_note', {
			workspace,
			entry,
			version
		}),
	history: (workspace: string, entry: string) =>
		call<{
			entry: string;
			versions: {
				version: number;
				written_at: string;
				session: string;
				changed: string[];
				reason: string | null;
			}[];
		}>('history', { workspace, entry }),
	version: (workspace: string, entry: string, version: number) =>
		call<{ version: Version }>('version', { workspace, entry, version }),
	compare: (workspace: string, entry: string, from: number, to: number) =>
		call<{ diff: Comparison }>('compare', { workspace, entry, from, to }),
	activity: (workspace: string, options: { session?: string; before?: number } = {}) =>
		call<{ items: ActivityItem[]; next_before: number | null }>('activity', {
			workspace,
			...options
		}),
	sessionLog: (workspace: string, session: string, before?: number) =>
		call<{ lines: LogLine[]; next_before: number | null }>('session_log', {
			workspace,
			session,
			before
		}),
	machineInstructions: () =>
		call<{ global: Instruction[]; harness: { harness: string; instructions: Instruction[] }[] }>(
			'machine_instructions'
		),
	workspaceInstructions: (workspace: string) =>
		call<{ instructions: Instruction[]; workflows: Workflow[] }>('workspace_instructions', {
			workspace
		}),
	buildReference: (target: ReferenceTarget) =>
		call<{ reference: string }>('build_reference', { target }),
	resolveReference: (reference: string) =>
		call<{ route: string }>('resolve_reference', { reference }),
	setupPrompt: (options: SetupOptions) => call<{ prompt: string }>('setup_prompt', { options }),
	appVersions: () => call<AppVersions>('app_versions'),
	skillInstall: (harness: string) => call<SkillStatus>('skill_install', { harness }),
	skillUpdate: (harness: string) => call<SkillStatus>('skill_update', { harness }),
	skillRemove: (harness: string) => call<SkillStatus>('skill_remove', { harness }),
	updateStatus: () => call<UpdateStatus>('update_status'),
	setUpdateCheck: (enabled: boolean) => call<UpdateStatus>('set_update_check', { enabled }),
	checkForUpdates: () => call<{ check: UpdateCheck; status: UpdateStatus }>('check_for_updates'),
	installUpdate: () => call<{ installed: string | null }>('install_update'),
	restartApp: () => call<null>('restart_app'),
	revealDataFolder: () => call<null>('reveal_data_folder'),
	dataMoveRecord: () => call<DataMoveRecord | null>('data_move_record'),
	platform: () => call<{ platform: Platform }>('platform'),
	quitApp: () => call<null>('quit_app'),
	syncStatus: () => call<SyncStatus>('sync_status'),
	/** Connects, sharing and renumbering exactly what Settings showed. */
	syncConnect: (
		url: string,
		token: string,
		workspaces: string[],
		machine: MachineShare,
		renumber: Renumbered[]
	) => call<SyncStatus>('sync_connect', { url, token, workspaces, machine, renumber }),
	syncDisconnect: (reason: string) => call<SyncStatus>('sync_disconnect', { reason }),
	/** The other machines' work, from this machine's read-only copies. */
	otherMachines: () => call<{ machines: OtherMachine[] }>('other_machines'),
	/** Sends what's queued and fetches the other machines' work at once. */
	syncNow: () => call<SyncedNow>('sync_now')
};
