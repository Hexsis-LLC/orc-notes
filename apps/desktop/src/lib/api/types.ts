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

export type WorkspaceCard = Workspace & {
	open_sessions: number;
	waiting_on_human: number;
	reference: string;
};

export type Session = {
	name: string;
	harness: string;
	state: 'open' | 'closed';
	created_at: string;
	last_activity_at: string | null;
	closed_at: string | null;
	unfinished_count: number;
	/** Open fog only. */
	fog_count: number;
};

export type Status = { name: string; group: Group; needs_human: boolean };

export type Workflow = {
	name: string;
	statuses: Status[];
	/** A `from` of null means from any status. */
	transitions: { from: string | null; to: string }[];
};

/** One row in a list, a card, or a Waiting on you item. Never a body or a human note's text. */
export type EntrySummary = {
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
};

export type EntryDetail = EntrySummary & {
	body: string;
	blocked_by: string[];
	related_to: string[];
	created_at: string;
};

export type FogItem = {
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
	layer: 'global' | 'harness' | 'workspace';
	harness: string | null;
	/** As the core prints it: "start", "close", or "every:<N>". */
	cadence: string;
	text: string;
	reference: string;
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
};

export type MapScope = { session?: string; entry?: string };

export type MapResult = {
	scope: string;
	entry: MapNode | null;
	sessions: { session: string; entries: MapNode[]; fog: FogItem[] }[];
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

export type ActivityItem = {
	version_id: number;
	entry: string;
	title: string;
	version: number;
	session: string;
	written_at: string;
	changed: string[];
};

export type LogLine = { row: number; text: string; written_at: string; entries: string[] };

export type SkillStatus = {
	harness: string;
	path: string;
	installed: boolean;
	version: string | null;
};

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
	state: 'ready' | 'missing' | 'older' | 'newer';
	path: string;
	schema_version: number | null;
	app_schema_version: number;
};
