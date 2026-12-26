// Shared builders for front-end tests of the entry views.
import type { EntrySummary, Session, Workflow } from '$lib/api';

export function summary(
	id: string,
	extra: Partial<EntrySummary> & Pick<EntrySummary, 'status_group'>
): EntrySummary {
	return {
		title: `Entry ${id}`,
		workflow: 'work',
		status: extra.status_group === 'in_progress' ? 'doing' : extra.status_group,
		needs_human: false,
		session: 'orchestrator',
		parent: null,
		version: 1,
		updated_at: new Date(Date.now() - 60 * 60_000).toISOString(),
		deleted: false,
		has_human_note: false,
		id,
		...extra
	};
}

export const testWorkflows: Workflow[] = [
	{
		name: 'work',
		statuses: [
			{ name: 'todo', group: 'todo', needs_human: false },
			{ name: 'doing', group: 'in_progress', needs_human: false },
			{ name: 'needs-human', group: 'waiting', needs_human: true },
			{ name: 'done', group: 'done', needs_human: false }
		],
		transitions: []
	},
	{
		name: 'question',
		statuses: [
			{ name: 'open', group: 'todo', needs_human: false },
			{ name: 'asked', group: 'waiting', needs_human: true }
		],
		transitions: []
	}
];

export const testSessions: Session[] = [
	{
		name: 's1',
		harness: 'claude-code',
		state: 'open',
		created_at: '2026-11-28T00:00:00.000Z',
		last_activity_at: '2026-11-29T00:00:00.000Z',
		closed_at: null,
		unfinished_count: 1,
		fog_count: 0
	}
];

export function settle(): Promise<void> {
	return new Promise((resolve) => setTimeout(resolve, 0))
		.then(() => new Promise((resolve) => setTimeout(resolve, 0)))
		.then(() => new Promise((resolve) => setTimeout(resolve, 0)));
}

/**
 * `resolve_reference` for a workspace every machine holds: a link that names
 * no machine opens on the machine that wrote the text it's in.
 */
export function resolveWhereWritten({ reference, written_on }: Record<string, unknown>) {
	const machine = written_on ? `/m/${written_on}` : '';
	return { route: `${machine}/w/${String(reference).slice('orcnotes://'.length)}`, notice: null };
}
