import { invoke } from '@tauri-apps/api/core';
import { ApiError } from './errors';
import { splitKey } from '$lib/nav/machine';
import { forgetDeleted, moveViews } from '$lib/prefs/preferences.svelte';
import type {
	DeletedName,
	ActivityCursor,
	ActivityItem,
	Comparison,
	DatabaseStatus,
	EntryDetail,
	EntryPlace,
	EntrySummary,
	Filter,
	FogItem,
	Instruction,
	Harness,
	SessionLogPage,
	SessionOverview,
	WaitingEntry,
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
	CloseBehaviour,
	CloseChoice,
	CloseSettings,
	SkillStatus,
	MachineShare,
	DeletePreview,
	WorkspaceDeleted,
	Renumbered,
	SyncStatus,
	UpdateCheck,
	UpdateStatus,
	Version,
	Workflow,
	Workspace,
	WorkspaceCard,
	MachineRef,
	HeldOn,
	Joined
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
	'session_overview',
	'harnesses',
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
	'sync_now',
	'workspace_delete_preview',
	'workspace_delete',
	'close_behaviour',
	'set_close_behaviour',
	'answer_close'
] as const;

export type CommandName = (typeof commandNames)[number];

/** Who follows a workspace's rename when a command refuses its former name. */
let renameFollower: ((error: ApiError, machine: string | null) => void) | null = null;

/**
 * Sets the one handler every command's `WORKSPACE_RENAMED` goes to, but a
 * reference's (workspace-rename FR-018), or none with null. The app's root
 * layout sets it, so the client stays free of navigation.
 */
export function setRenameFollower(
	follower: ((error: ApiError, machine: string | null) => void) | null
): void {
	renameFollower = follower;
}

/** Who leaves a deleted workspace when a command refuses it as deleted. */
let deleteFollower: ((error: ApiError, machine: string | null) => boolean) | null = null;

/**
 * Sets the one handler every command's `WORKSPACE_DELETED` goes to
 * (workspace-delete FR-020), or none with null. The app's root layout sets
 * it, as it does the rename follower.
 */
export function setDeleteFollower(
	follower: ((error: ApiError, machine: string | null) => boolean) | null
): void {
	deleteFollower = follower;
}

async function call<T>(command: CommandName, args: Record<string, unknown> = {}): Promise<T> {
	let value: T;
	try {
		value = await invoke<T>(command, args);
	} catch (reason) {
		const error = ApiError.from(reason);
		// The machine the read named: another machine's workspace was renamed
		// there, so its key and path name that machine (sync-service FR-030).
		const machine = typeof args.machine === 'string' ? args.machine : null;
		// A reference names its machine in its own text, which the refusal
		// doesn't carry, so the router follows its rename and its delete
		// (open.ts).
		if (error.code === 'WORKSPACE_RENAMED' && command !== 'resolve_reference') {
			renameFollower?.(error, machine);
		}
		// A delete preview's row in Settings › Workspaces is going, and the
		// delete that took it says so itself (review of #184, L2). The
		// follower says whether it left the route, which marks the refusal.
		if (
			error.code === 'WORKSPACE_DELETED' &&
			command !== 'resolve_reference' &&
			command !== 'workspace_delete_preview' &&
			deleteFollower?.(error, machine)
		) {
			error.followed = true;
		}
		throw error;
	}
	// A rename the app never met as a refusal still moves the view it
	// remembered for the workspace's former name (FR-019).
	if (command === 'workspaces') {
		const { workspaces = [], deleted = [] } = value as {
			workspaces?: WorkspaceCard[];
			deleted?: DeletedName[];
		};
		// A delete the app never met as a refusal, from the CLI or while the
		// app was closed, still forgets what it remembered (workspace-delete
		// FR-020). It goes first, so a workspace renamed into a deleted name
		// then moves its own view over the deleted one's.
		forgetDeleted(deleted, workspaces);
		moveViews(workspaces);
	}
	return value;
}

/**
 * A workspace key's name and machine as the commands take them: another
 * machine's workspace is read from its read-only copy (sync-service FR-030).
 */
function on(key: string): { workspace: string; machine?: string } {
	const { name, machine } = splitKey(key);
	return machine ? { workspace: name, machine } : { workspace: name };
}

export const api = {
	databaseStatus: () => call<DatabaseStatus>('database_status'),
	workspaces: () => call<{ workspaces: WorkspaceCard[]; deleted: DeletedName[] }>('workspaces'),
	waitingOnYou: () =>
		call<{
			total: number;
			workspaces: (Joined & {
				workspace: string;
				entries: WaitingEntry[];
				machine: MachineRef | null;
				read_only: boolean;
			})[];
		}>('waiting_on_you'),
	workspace: (workspace: string) =>
		call<
			Joined & {
				workspace: Workspace;
				sessions: Session[];
				workflows: Workflow[];
				reference: string;
				held_on?: HeldOn;
			}
		>('workspace', on(workspace)),
	entries: (workspace: string, filter: Filter) =>
		call<{ entries: EntrySummary[]; fog: FogItem[] }>('entries', { ...on(workspace), filter }),
	map: (workspace: string, scope: MapScope) => call<MapResult>('map', { ...on(workspace), scope }),
	entry: (workspace: string, entry: string) =>
		call<{
			entry: EntryDetail;
			children: EntrySummary[];
			blocks: EntrySummary[];
			fog: FogItem[];
			deleted_links: string[];
			/** The entry kept in place of each linked one that was merged, by its ID. */
			kept?: Record<string, EntryPlace>;
		}>('entry', { ...on(workspace), entry }),
	humanNote: (workspace: string, entry: string, version?: number) =>
		call<{ entry: string; version: number; human_note: string | null }>('human_note', {
			...on(workspace),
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
				/** Whether the agent kept the human note as it was (agent-friction FR-022). */
				human_note_unchanged?: boolean;
			}[];
		}>('history', { ...on(workspace), entry }),
	version: (workspace: string, entry: string, version: number) =>
		call<{ version: Version }>('version', { ...on(workspace), entry, version }),
	compare: (workspace: string, entry: string, from: number, to: number) =>
		call<{ diff: Comparison }>('compare', { ...on(workspace), entry, from, to }),
	activity: (workspace: string, options: { session?: string; before?: ActivityCursor } = {}) =>
		call<{ items: ActivityItem[]; next_before: ActivityCursor | null }>('activity', {
			...on(workspace),
			...options
		}),
	sessionLog: (workspace: string, session: string, before?: number) =>
		call<SessionLogPage>('session_log', {
			...on(workspace),
			session,
			before
		}),
	/** A session's Overview: from this machine, or another machine's copy. */
	sessionOverview: (workspace: string, session: string) =>
		call<SessionOverview>('session_overview', { ...on(workspace), session }),
	/** Every harness the app can name, built-in and registered. */
	harnesses: () => call<{ harnesses: Harness[] }>('harnesses'),
	machineInstructions: () =>
		call<{
			global: Instruction[];
			harness: { harness: string; instructions: Instruction[] }[];
			/** This machine once it has connected (sync-service FR-036). */
			this_machine?: MachineRef | null;
		}>('machine_instructions'),
	workspaceInstructions: (workspace: string) =>
		call<{ instructions: Instruction[]; workflows: Workflow[] }>(
			'workspace_instructions',
			on(workspace)
		),
	/** Names the owning machine when the target's workspace key names one. */
	buildReference: (target: ReferenceTarget) => {
		if (!('workspace' in target) || !target.workspace) {
			return call<{ reference: string }>('build_reference', { target });
		}
		const { workspace, ...machine } = on(target.workspace);
		return call<{ reference: string }>('build_reference', {
			target: { ...target, workspace },
			...machine
		});
	},
	/** `writtenOn` is the other machine whose text the reference is a link in, by its global ID. */
	resolveReference: (reference: string, writtenOn: string | null = null) =>
		call<{
			route: string;
			notice: string | null;
			/** Each other machine with a workspace of the same name, and the reference that opens it. */
			elsewhere?: { machine: MachineRef; reference: string }[];
		}>('resolve_reference', writtenOn ? { reference, written_on: writtenOn } : { reference }),
	setupPrompt: (options: SetupOptions) => call<{ prompt: string }>('setup_prompt', { options }),
	appVersions: () => call<AppVersions>('app_versions'),
	skillInstall: (harness: string) => call<SkillStatus>('skill_install', { harness }),
	skillUpdate: (harness: string) => call<SkillStatus>('skill_update', { harness }),
	skillRemove: (harness: string) => call<SkillStatus>('skill_remove', { harness }),
	updateStatus: () => call<UpdateStatus>('update_status'),
	setUpdateCheck: (enabled: boolean) => call<UpdateStatus>('set_update_check', { enabled }),
	checkForUpdates: () => call<{ check: UpdateCheck; status: UpdateStatus }>('check_for_updates'),
	installUpdate: () =>
		call<{ installed: string | null; downloaded: string | null }>('install_update'),
	restartApp: () => call<null>('restart_app'),
	revealDataFolder: () => call<null>('reveal_data_folder'),
	dataMoveRecord: () => call<DataMoveRecord | null>('data_move_record'),
	platform: () => call<{ platform: Platform }>('platform'),
	quitApp: () => call<null>('quit_app'),
	closeBehaviour: () => call<CloseSettings>('close_behaviour'),
	setCloseBehaviour: (onClose: CloseBehaviour) =>
		call<CloseSettings>('set_close_behaviour', { on_close: onClose }),
	/** Answers the close prompt; with `remember`, it becomes the close behaviour. */
	answerClose: (choice: CloseChoice, remember: boolean) =>
		call<null>('answer_close', { choice, remember }),
	syncStatus: () => call<SyncStatus>('sync_status'),
	/**
	 * Connects, sharing and renumbering exactly what Settings showed.
	 * `abandonDeletes` names the workspaces whose unsent deletes the person
	 * typed to abandon (workspace-delete FR-014).
	 */
	syncConnect: (
		url: string,
		token: string,
		workspaces: string[],
		machine: MachineShare,
		renumber: Renumbered[],
		abandonDeletes: string[] = []
	) =>
		call<SyncStatus>('sync_connect', {
			url,
			token,
			workspaces,
			machine,
			renumber,
			abandon_deletes: abandonDeletes
		}),
	syncDisconnect: (reason: string, abandonDeletes: string[] = []) =>
		call<SyncStatus>('sync_disconnect', { reason, abandon_deletes: abandonDeletes }),
	/** The other machines' work, from this machine's read-only copies. */
	otherMachines: () =>
		call<{ machines: OtherMachine[]; this_machine: MachineRef | null }>('other_machines'),
	/** Sends what's queued and fetches the other machines' work at once. */
	syncNow: () => call<SyncedNow>('sync_now'),
	/**
	 * What deleting a workspace would remove, or why it can't be deleted here;
	 * another machine's, by its key, counted from that machine's copy.
	 */
	workspaceDeletePreview: (key: string) => call<DeletePreview>('workspace_delete_preview', on(key)),
	/** Deletes a workspace once `confirm`, the name the person typed, is its name. */
	workspaceDelete: (workspace: string, confirm: string) =>
		call<WorkspaceDeleted>('workspace_delete', { workspace, confirm })
};
