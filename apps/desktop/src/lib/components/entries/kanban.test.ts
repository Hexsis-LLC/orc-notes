import { describe, expect, it } from 'vitest';
import type { EntrySummary, Workflow } from '$lib/api';
import { kanbanColumns } from './kanban';

const workflows: Workflow[] = [
	{
		name: 'work',
		statuses: [
			{ name: 'todo', group: 'todo', needs_human: false },
			{ name: 'doing', group: 'in_progress', needs_human: false },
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

const entry = (
	id: string,
	workflow: string,
	status: string,
	status_group: EntrySummary['status_group']
): EntrySummary => ({
	id,
	title: id,
	workflow,
	status,
	status_group,
	needs_human: false,
	session: 's1',
	parent: null,
	version: 1,
	updated_at: '2026-11-29T00:00:00.000Z',
	deleted: false,
	has_human_note: false
});

const entries = [
	entry('e1', 'work', 'todo', 'todo'),
	entry('e2', 'work', 'doing', 'in_progress'),
	entry('e3', 'question', 'open', 'todo')
];

describe('Given entries in two workflows', () => {
	describe('When no workflow is filtered', () => {
		const columns = kanbanColumns(entries, workflows, undefined);

		it('Then there is one column per status group', () => {
			expect(columns.map((c) => c.label)).toEqual(['To do', 'In progress', 'Waiting', 'Done']);
		});

		it("Then a group's column holds that group's entries from every workflow", () => {
			expect(columns[0].entries.map((e) => e.id)).toEqual(['e1', 'e3']);
		});
	});

	describe('When the workflow filter is work', () => {
		const columns = kanbanColumns(entries, workflows, 'work');

		it("Then the columns are work's statuses in order", () => {
			expect(columns.map((c) => c.label)).toEqual(['todo', 'doing', 'done']);
		});

		it("Then a status's column holds only that status's entries", () => {
			expect(columns[1].entries.map((e) => e.id)).toEqual(['e2']);
		});
	});
});
