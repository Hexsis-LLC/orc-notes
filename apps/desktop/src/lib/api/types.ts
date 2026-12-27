// The shapes the app's commands return, as docs/design/desktop-app.md's
// command contract defines them. Field names are snake_case, times are
// RFC 3339 in UTC, and IDs are strings such as "e12".

export type Group = 'todo' | 'in_progress' | 'waiting' | 'done';

export type Workspace = {
	name: string;
	repo_root: string | null;
	created_at: string;
	last_activity_at: string | null;
};

/** A machine, by its global ID and name (sync-service FR-029). */
export type MachineRef = { id: string; name: string };

/** Where a read of another machine's work came from (sync-service FR-030). */
export type HeldOn = {
	machine: MachineRef;
	/** When the service received the last operation its copy applied. */
	as_of: string | null;
	stopped: { machine: string; seq: number; why: string } | null;
};

/**
 * Whose an item of a shared workspace's joined list is (sync-service FR-064):
 * its machine, the name its workspace has there, whether it's read-only
 * here, and the reference that opens it on every machine. Absent outside a
 * shared workspace. Short IDs repeat across machines, so an item is known by
 * these and its ID together (`itemKey`, lib/nav/machine.ts).
 */
export type Marks = {
	machine?: MachineRef | null;
	workspace?: string;
	read_only?: boolean;
	reference?: string;
};

/** An entry of a shared workspace, by where it is: enough to link to it. */
export type EntryPlace = Marks & { entry: string; title: string };

/**
 * One side of a merge an agent made in a shared workspace (sync-service
 * FR-065), as the other side names it: the entry, who merged them and why,
 * and whether the duplicate changed since, so it's listed again.
 */
export type Merge = EntryPlace & {
	/** Whether the kept entry carries on another machine's work. */
	adopted: boolean;
	reason: string;
	merged_by: MachineRef | null;
	merged_at: string;
	changed_since: boolean;
};

/** One machine's part of a shared workspace, and how old it is (sync-service FR-064). */
export type Part = {
	machine: MachineRef | null;
	/** Its workspace's name on that machine. */
	workspace: string;
	read_only: boolean;
	/** When the service received the last operation its copy applied; null for this machine's. */
	as_of: string | null;
	stopped: StoppedCopyInfo | null;
};

/** What a shared workspace's card, group, and detail add: each part, this machine's first. */
export type Joined = {
	parts?: Part[];
	/** How many more machines' parts are linked but haven't arrived here. */
	not_here_yet?: number;
};

/** Who owns an entry: its session, that session's harness, and its machine. */
export type Owner = { session: string; harness: string; machine: MachineRef | null };

/** Where a workspace lives on a machine: its repository's root, or the
 * folder a workspace outside any repository was made in. */
export type Location = { path: string; kind: 'repository' | 'folder' };

/** One machine a workspace is on (workspace-locations FR-005). */
export type MachinePlace = {
	machine: { id: string | null; name: string | null; slot: number | null };
	/** This machine. */
	this: boolean;
	/** The machine whose database holds the card's workspace. */
	home: boolean;
	/** `linked` for another machine's part of a shared workspace's card. */
	relation: 'home' | 'same_repository' | 'linked';
	/** Null for this machine. */
	status: 'live' | 'seen' | 'never_connected' | null;
	last_seen: string | null;
	/** That machine's workspace's name. */
	workspace: string;
	/** Null while that machine hasn't sent it. */
	location: Location | null;
};

/**
 * A workspace the record of deletions names, with the machine whose
 * read-only copy held it, or null for this machine's, and when it was last
 * deleted (workspace-delete FR-020).
 */
export type DeletedName = { workspace: string; machine: string | null; deleted_at: string };

export type WorkspaceCard = Workspace &
	Joined & {
		open_sessions: number;
		waiting_on_human: number;
		reference: string;
		/** Its location on this machine; null while none is recorded. */
		location: Location | null;
		/** The machines it's on, the one that holds it first. */
		machines: MachinePlace[];
		/** The names it had before a rename, oldest first. */
		former_names: string[];
		/** Its open sessions, with their harnesses and machines. */
		sessions?: (Marks & { name: string; harness: string; machine: MachineRef | null })[];
		/** The machine that owns it, or null for this machine when it isn't connected. */
		machine?: MachineRef | null;
		/** Whether it's another machine's, read from its read-only copy. */
		read_only?: boolean;
		as_of?: string | null;
		stopped?: HeldOn['stopped'];
	};

export type Session = Marks & {
	name: string;
	harness: string;
	state: 'open' | 'closed';
	created_at: string;
	last_activity_at: string | null;
	closed_at: string | null;
	unfinished_count: number;
	/** Open fog only. */
	fog_count: number;
	/** The machine it runs on (sync-service FR-029). */
	machine?: MachineRef | null;
};

export type Status = { name: string; group: Group; needs_human: boolean };

export type Workflow = {
	name: string;
	statuses: Status[];
	/** A `from` of null means from any status. */
	transitions: { from: string | null; to: string }[];
};

/** One row in a list, a card, or a Waiting on you item. Never a body or a human note's text. */
export type EntrySummary = Marks & {
	id: string;
	title: string;
	workflow: string;
	status: string;
	status_group: Group;
	needs_human: boolean;
	session: string;
	parent: string | null;
	version: number;
	updated_at: string;
	deleted: boolean;
	has_human_note: boolean;
	/** What's inside it, or null when nothing is (FR-040). */
	rollup?: Rollup | null;
	/** Who owns it (sync-service FR-029). */
	owner?: Owner;
	/** Whether it is parked now (wake-triggers-deadlines FR-001). */
	parked?: boolean;
	/** When it is parked until, or null. */
	revisit_at?: string | null;
	/** The entry it is parked until finishes, or null (wake-triggers-deadlines FR-011). */
	wake_on?: WakeOn | null;
	/** Why it is parked, or null. */
	park_reason?: string | null;
	/** When the real world needs it by, or null (wake-triggers-deadlines FR-012). */
	deadline_at?: string | null;
	/** Where it stands against its deadline, or null without one (wake-triggers-deadlines FR-019). */
	deadline_state?: DeadlineState | null;
	/**
	 * When an unfinished entry's deadline comes within its workspace's
	 * warning, so a view kept open can mark it near; only the app's Waiting
	 * on you and entry reads give it (review cycle 1 of wake-triggers-deadlines).
	 */
	deadline_near_at?: string | null;
	/** The entries merged into it, when there are some (sync-service FR-065). */
	merged?: Merge[];
	/** What it was merged into; a list has it only when it changed since, or both show. */
	merged_into?: Merge;
};

/** The entry a park waits on: its ID, its title, and whether it finished or was deleted. */
export type WakeOn = { entry: string; title: string; finished: boolean };

/**
 * Where an entry stands against its deadline: unfinished and `near` (within
 * the workspace's warning), `passed`, or `later`; finished and `met` or `missed`.
 */
export type DeadlineState = 'near' | 'passed' | 'later' | 'met' | 'missed';

/** An entry in Waiting on you, with when it began waiting (wake-triggers-deadlines FR-029). */
export type WaitingEntry = EntrySummary & { waiting_since: string | null };

export type EntryDetail = EntrySummary & {
	body: string;
	blocked_by: string[];
	related_to: string[];
	created_at: string;
};

export type FogItem = Marks & {
	id: string;
	title: string;
	session: string;
	entry: string | null;
	created_at: string;
	updated_at: string;
	/** Null while the fog item is open. */
	resolution: null | 'promoted' | 'dismissed';
	resolved_at: string | null;
	/** A dismissal's reason. */
	reason: string | null;
	promoted_entry: string | null;
};

export type Instruction = {
	id: string;
	layer: 'global' | 'harness' | 'machine' | 'workspace';
	harness: string | null;
	/** As the core prints it: "start", "close", or "every:<N>". */
	cadence: string;
	text: string;
	reference: string;
	/** Which sessions it applies to, and the one machine it's kept to, if any (sync-service FR-036). */
	scope?: {
		layer: 'global' | 'harness' | 'machine' | 'workspace';
		harness: string | null;
		machine: MachineRef | null;
	};
	/** The machine that owns it; null for a workspace instruction, or before this machine connects. */
	owner?: MachineRef | null;
	/**
	 * Why another machine's instruction kept here doesn't apply here, as the
	 * CLI says it: `removed` when the sync service no longer lists its
	 * machine, or `held back`. Absent when it applies or nothing has judged it.
	 */
	not_applied?: string;
};

/** ADR 0003's filters, in its order. */
export type Filter = {
	session?: string;
	workflow?: string;
	status?: string;
	group?: Group;
	needs_human?: boolean;
	parent?: string;
	text?: string;
	all?: boolean;
	deleted?: boolean;
};

/** An entry a roll-up names, with the entry it's part of. */
export type RolledEntry = { id: string; title: string; parent: string | null };

/**
 * What's inside an entry at any depth (FR-040): its descendants waiting on
 * the human, done of total, open fog, and how many are blocked.
 */
export type Rollup = {
	waiting: RolledEntry[];
	done: number;
	total: number;
	open_fog: number;
	blocked: number;
};

export type MapNode = {
	id: string;
	title: string;
	session: string;
	status: string;
	status_group: Group;
	needs_human: boolean;
	has_human_note: boolean;
	blocked_by: string[];
	children: MapNode[];
	fog: FogItem[];
	/** What's inside it, or null when nothing is (FR-040). */
	rollup?: Rollup | null;
};

export type MapScope = { session?: string; entry?: string };

/** A session's entries and fog on the map. */
export type MapLane = Marks & { session: string; entries: MapNode[]; fog: FogItem[] };

export type MapResult = {
	scope: string;
	entry: MapNode | null;
	sessions: MapLane[];
};

export type Version = {
	entry: string;
	version: number;
	written_at: string;
	session: string;
	changed: string[];
	snapshot: Record<string, unknown> & { has_human_note: boolean };
};

export type Comparison = {
	entry: string;
	from: number;
	to: number;
	fields: { field: string; before: unknown; after: unknown }[];
	/** A unified line diff, or null when the body didn't change. */
	body_diff: string | null;
	human_note_diff: string | null;
};

/**
 * Where the next, older page of an activity feed starts: before one version,
 * or, in a shared workspace's, before one in each part, by its global ID.
 */
export type ActivityCursor = number | Record<string, number>;

export type ActivityItem = Marks & {
	version_id: number;
	entry: string;
	title: string;
	version: number;
	session: string;
	written_at: string;
	changed: string[];
};

/** A harness the app can name (session-overview-harness FR-026). */
export type Harness = {
	id: string;
	name: string;
	built_in: boolean;
	/** The machine that registered it; null for a built-in one or this machine's own. */
	machine: MachineRef | null;
};

/** An instruction that applies to a session, with its pending mark (FR-020). */
export type OverviewInstruction = Omit<Instruction, 'reference'> & {
	pending: { moment: 'start' | 'write' | 'close'; due_at: string } | null;
};

/** Where a session's context check stands (FR-021). */
export type ContextCheckView =
	| {
			state: 'due';
			writes_since: number;
			every: number;
			active_secs: number;
			after_secs: number;
	  }
	| {
			state: 'not_due';
			writes_since: number;
			every: number;
			active_secs: number;
			after_secs: number;
			writes_left: number;
			active_secs_left: number;
	  }
	| { state: 'closed' }
	/** Another machine's copy doesn't hold what this needs. */
	| { state: 'unknown' };

/** Everything a session's Overview tab shows (FR-017 to FR-022). */
export type SessionOverview = {
	session: Session;
	/** The harness it started in. */
	started_in: string;
	/** Every move between harnesses, newest first. */
	moves: { from: string; to: string; at: string }[];
	waiting_count: number;
	instructions: {
		global: OverviewInstruction[];
		harness: OverviewInstruction[];
		machine: OverviewInstruction[];
		workspace: OverviewInstruction[];
	};
	check: ContextCheckView;
	held_on?: HeldOn;
};

export type LogLine = { row: number; text: string; written_at: string; entries: string[] };

/** A page of a session's log, newest first, and the cursor for the next. */
export type SessionLogPage = {
	lines: LogLine[];
	next_before: number | null;
	/** On the last page: lines from this time and before may have been removed. */
	removed_before?: string;
};

/** How a copy of the skill compares with the app's. */
export type SkillCopy = 'missing' | 'current' | 'newer' | 'outdated' | 'foreign' | 'unreadable';

/** Orc Notes' copy of the skill in one skill folder (harness-agent-skills FR-030). */
export type SkillStatus = {
	/** The skill folder's ID, which the skill commands take: `claude-code` or `shared`. */
	folder: string;
	/** The harnesses the copy serves, by ID. */
	harnesses: string[];
	path: string;
	installed: boolean;
	version: string | null;
	/** The installed copy's content hash, when its marker records one. */
	content?: string | null;
	copy?: SkillCopy;
};

/** A copy of the skill in a folder Orc Notes only reads (harness-agent-skills FR-031). */
export type OtherCopy = {
	path: string;
	/** The harnesses that load it, by ID. */
	readers: string[];
	/** The workspace whose repository holds it, or null for one in the person's own folders. */
	workspace: string | null;
	copy: SkillCopy;
	version: string | null;
};

/** Everything the Settings screen shows about versions and the app (FR-021, FR-036). */
export type AppVersions = {
	app: { version: string };
	cli: {
		found: boolean;
		version: string | null;
		path: string | null;
		matches?: boolean;
		/** Whether PATH finds it: false for one found only beside the app, on Windows. */
		on_path?: boolean;
	};
	skills: SkillStatus[];
	/** The skill the app bundles, and whether an agent has acknowledged it. */
	skill?: { version: string; content: string; acknowledged: boolean | null };
	/** The copies that aren't the app's, in folders Orc Notes only reads. */
	other_copies?: OtherCopy[];
	about?: { license: string; repository: string; data_dir: string };
	mismatch: boolean;
};

/** What the move from OR Notes did: the record it left in the data folder (rename track FR-005). */
export type DataMoveRecord = {
	from: string;
	to: string;
	backup: string;
	moved_at: string;
	version: string;
};

/** The settings the CLI and the app share (FR-037). */
export type UpdateSettings = {
	check_for_updates: boolean;
	last_checked_at: string | null;
	last_attempted_at: string | null;
	latest_release: string | null;
	acknowledged_releases: string[];
};

export type Availability =
	{ state: 'unknown' } | { state: 'up_to_date' } | { state: 'newer'; version: string };

/** Where the app's update install stands, kept by the app (release-homebrew FR-010). */
export type Install =
	| { state: 'idle' }
	| { state: 'installing'; downloaded: number; total: number | null }
	| { state: 'installed'; version: string }
	/** Verified, and installed by the restart: Windows (windows-updater FR-002). */
	| { state: 'downloaded'; version: string };

/** The platform the app runs on (release-arch-linux FR-007, FR-008; windows-release FR-008). */
export type Platform = 'macos' | 'linux' | 'windows' | 'other';

/** What closing the main window does (close-to-menu-bar FR-001). */
export type CloseBehaviour = 'ask' | 'keep_running' | 'quit';

/** An answer to the close prompt (close-to-menu-bar FR-005). */
export type CloseChoice = 'keep_running' | 'quit';

/** `close_behaviour`'s object (close-to-menu-bar FR-011). */
export type CloseSettings = {
	on_close: CloseBehaviour;
	/**
	 * Whether the window can be kept running now: always on macOS, and on
	 * Linux only while a bar shows the tray icon. Without one, closing quits.
	 */
	can_keep_running: boolean;
};

/**
 * How this platform gets each release: the app's updater, the system's
 * package manager, or the installer the app's updater downloads and runs.
 */
export type UpdateDelivery = 'app_updater' | 'package_manager' | 'installer';

/** Whether this build can update, and what the last check found (FR-037). */
export type UpdateStatus = {
	enabled: boolean;
	/** How this platform gets each release. */
	delivery: UpdateDelivery;
	/** The commands that update the package, where the system's package manager does; empty otherwise. */
	package_update_commands: string[];
	reason: string | null;
	settings: UpdateSettings;
	settings_path: string;
	availability: Availability;
	repository: string;
	install: Install;
	/** Whether a check, by hand or automatic, is asking for the newest release now. */
	checking: boolean;
};

export type UpdateCheck =
	| { outcome: 'disabled'; reason: string }
	| { outcome: 'off' }
	| { outcome: 'not_due' }
	| { outcome: 'checked'; availability: Availability }
	/** Another check was already asking; its end comes as `update-check-finished`. */
	| { outcome: 'checking' };

/** What a reference can name, for build_reference. */
export type ReferenceTarget =
	| { kind: 'workspace'; workspace: string }
	| { kind: 'session'; workspace: string; session: string }
	| { kind: 'entry'; workspace: string; entry: string }
	| { kind: 'human_note'; workspace: string; entry: string }
	| { kind: 'version'; workspace: string; entry: string; version: number }
	| { kind: 'compare'; workspace: string; entry: string; from: number; to: number }
	| { kind: 'view'; workspace: string; filter: Filter }
	| { kind: 'instruction'; workspace: string | null; instruction: string };

export type DatabaseStatus = {
	state: 'ready' | 'missing' | 'older' | 'newer' | 'blocked';
	path: string;
	schema_version: number | null;
	app_schema_version: number;
	/** Why the data folder can't be used yet, while `state` is `blocked` (rename track). */
	code?: string;
	message?: string;
	detail?: string | null;
};

/** What tailors the setup prompt (FR-046): the harness, and optionally the
 * repository's path, the session's name, and the repository rule. */
export type SetupOptions = {
	harness: string;
	/** A harness that isn't built in: its display name, which the prompt registers. */
	harness_name?: string | null;
	repository: string | null;
	session: string | null;
	repository_rule: boolean;
};

/** A machine the sync service knows, as it last reported it (sync-service FR-013). */
export type SyncMachine = {
	id: string;
	name: string;
	slot: number;
	version: string | null;
	status: 'live' | 'seen' | 'never_connected';
	last_seen: string | null;
	/** Whether it's this machine. */
	this: boolean;
};

/** This machine's connection, as `sync.json` holds it. */
export type SyncConnection = {
	service: { url: string; id: string };
	machine: { id: string; name: string; slot: number };
	machines: { id: string; name: string; slot: number }[];
	connected_at: string;
	/** When the service said the admin removed this machine. */
	removed_at: string | null;
};

/** Where the app's live stream to the sync service stands. */
export type SyncStream =
	| { state: 'off' }
	| { state: 'connecting' }
	/** Saving what the service held for this machine, before the stream opens; at least one page is saved. */
	| { state: 'catching_up' }
	| { state: 'live'; since: string }
	| { state: 'retrying'; why: string; retry_in_seconds: number }
	/** Another machine's work couldn't be saved here, as on a full disk; it comes again. */
	| { state: 'unsaved'; why: string; retry_in_seconds: number }
	| { state: 'removed' }
	| { state: 'token_replaced' }
	/** Waiting for the CLI to create the database or migrate it to the app's own schema, which the app never does (issue #214). */
	| { state: 'waiting_for_database' };

/** `sync_status`: the connection and what the app's sync worker knows. */
export type SyncStatus = {
	connected: boolean;
	connection: SyncConnection | null;
	last_disconnect: {
		at: string;
		reason: string;
		service_url: string;
		machine_name: string;
		/** The connection it paused: it keeps recording its writes, as that machine, to send when it connects again. */
		paused: SyncConnection | null;
	} | null;
	stream: SyncStream;
	machines: SyncMachine[];
	service_version: string | null;
	/** The workspaces connecting would share, by name; empty once connected. */
	to_share: string[];
	/** This machine's own instructions and policies connecting would share, for other machines to show read-only; empty once connected. */
	to_share_machine: MachineShare;
	/** The instructions connecting would renumber first; empty once connected. */
	to_renumber: Renumbered[];
	/** The instructions connecting renumbered, old number to now; empty until connected. */
	renumbered: Renumbered[];
	/** How many seconds this machine's clock is ahead of the service's, from its last `hello`; null before one (sync-service FR-018). */
	skew_seconds: number | null;
	/** The read-only copies of other machines that stopped at an operation they couldn't apply. */
	stopped: StoppedCopyInfo[];
	/** The operation this machine stopped at because this version of Orc Notes can't read it; null while it hasn't (sync-service FR-021). */
	update_required: UpdateRequired | null;
	/** What keeps this machine's old changes on the service, though a full copy could replace them; null while nothing does (prune-old-work FR-006). */
	old_changes: OldChanges | null;
};

/** Why old changes stay on the service, in the CLI's words, and what to do about it. */
export type OldChanges =
	| {
			reason: 'machines';
			/** The machines that don't read a full copy yet; one that never connected has no version. */
			machines: { name: string; version: string | null }[];
			why: string;
			way_out: string;
	  }
	| { reason: 'service'; why: string; way_out: string }
	| {
			reason: 'refused';
			/** The service's refusal. */
			code: string;
			message: string;
			/** When this machine tries again with a new copy; null when no time is set, and way_out says what it waits for. */
			again_at: string | null;
			why: string;
			way_out: string;
	  };

/** An operation this machine stopped at: nothing after it applies here until Orc Notes is updated (sync-service FR-021, FR-050). */
export type UpdateRequired = {
	/** The service's sequence number of the operation. */
	seq: number;
	op: string;
	/** The writing machine's ID. */
	machine: string;
	kind: string;
	/** Why this version can't read it. */
	why: string;
	/** The Orc Notes version that stopped at it. */
	version: string;
};

/** A machine's own global and harness instructions, by short ID, and global friction policies, as `<kind>: <mode>`. */
export type MachineShare = { instructions: string[]; friction_policies: string[] };

/** An instruction connecting gives a new number (ADR 0003). */
export type Renumbered = { from: string; to: string };

/** One other machine's work, from this machine's read-only copy of it (sync-service FR-018). */
export type OtherMachine = {
	id: string;
	/** Its name as the sync service last gave it, or its ID when the service hasn't. */
	name: string;
	slot: number | null;
	status: SyncMachine['status'] | null;
	/** Set when the copy stopped at an operation it couldn't apply. */
	stopped: StoppedCopyInfo | null;
	/** Whether the copy is being rebuilt; nothing is read from it until it's whole. */
	rebuilding?: boolean;
	/** Its global and harness instructions, as `machine_instructions` gives them here. */
	instructions: {
		global: Instruction[];
		harness: { harness: string; instructions: Instruction[] }[];
	};
	/** Its global friction policies, `all` for the policy of every kind; they apply only on it. */
	friction_policies: { kind: string; mode: 'surface' | 'fix' | 'instruct'; set_at: string }[];
};

/** What kind of stop a copy's is (issue #114). */
export type StopCause = 'unreadable' | 'holds_differed' | 'other';

/** A read-only copy of another machine that stopped, at the service's `seq`. */
export type StoppedCopyInfo = {
	machine: string;
	seq: number;
	why: string;
	/** Absent from a stop recorded before 0.5.1 read as any other. */
	cause?: StopCause;
};

/** What Sync now did (sync-service FR-024). */
export type SyncedNow = {
	sent: number;
	received: number;
	applied: number;
	waiting: number;
	seq: number;
	stopped: StoppedCopyInfo[];
	/** The copies waiting to apply their machine's delete again, as writing this machine's own database failed (workspace-delete FR-011). */
	retrying: { machine: string; seq: number; tries: number; why: string }[];
	/** The deletes this run ignored, each saying which: another machine's delete of a workspace its copy doesn't hold (workspace-delete FR-011). */
	ignored: string[];
	/** Whether it fetched the other machines' work again, as the service no longer held what this machine had seen. */
	rebuilt: boolean;
	/** How many of this machine's operations it sent again, as the service had lost them. */
	resent: number;
	/** How many workspaces it sent a full copy of (prune-old-work FR-005). */
	copied: number;
	/** How many of this machine's old changes the service dropped, which its full copies replace. */
	dropped: number;
	/** What it did, as a sentence. */
	summary: string;
};

/** What deleting a workspace would remove, as the CLI shows before the name is typed (workspace-delete FR-017). */
export type DeletePreview = {
	workspace: string;
	repo_root: string | null;
	/** Every session, open, closed, or deleted. */
	sessions: number;
	/** The open sessions' names. */
	open_sessions: string[];
	/** Every live entry. */
	entries: number;
	/** Live entries outside the done group. */
	unfinished_entries: number;
	fog_items: number;
	log_lines: number;
	workspace_instructions: number;
	/** For a shared workspace, the service it's erased from (null when on none) and the other machines; null when never shared. */
	shared: { service: string | null; machines: string[] } | null;
};

/** A workspace deleted in the app: what the delete did, and whether it still waits for the sync worker to send it. */
/** Why the record of deletions wasn't written, as the core says it. */
export type RecordFailure = {
	kind: 'unreadable' | 'unwritable';
	path: string;
	reason: string;
};

export type WorkspaceDeleted = {
	deleted: {
		workspace: string;
		repo_root: string | null;
		/** Whether the record of deletions holds it, so a checkout of it is told it was deleted. */
		record_written: boolean;
		record_failure: RecordFailure | null;
		checkpointed: boolean;
		/** Why the checkpoint failed, when it failed other than for a reader. */
		checkpoint_failure: string | null;
		left_service: boolean;
	};
	erasing: boolean;
};
