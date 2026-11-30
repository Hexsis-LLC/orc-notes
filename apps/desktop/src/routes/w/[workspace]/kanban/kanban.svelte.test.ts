import { render, screen } from '@testing-library/svelte';
import { flushSync } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { clearMocks, mockBackend } from '$lib/api/testing';
import { workspaceContext } from '$lib/components/workspace/context';
import { settle, summary, testSessions, testWorkflows } from '$lib/testing/entries';
import Page from './+page.svelte';

const state = vi.hoisted(() => ({ url: new URL('http://app/w/orc-notes/kanban') }));
vi.mock('$app/state', () => ({
	page: {
		get params() {
			return { workspace: 'orc-notes' };
		},
		get url() {
			return state.url;
		}
	}
}));
vi.mock('$app/navigation', () => ({ goto: vi.fn() }));

const entries = [
	summary('e1', { status_group: 'todo' }),
	summary('e2', { status_group: 'in_progress' }),
	summary('e3', { status_group: 'todo', workflow: 'question', status: 'open' })
];

async function show(search: string) {
	state.url = new URL(`http://app/w/orc-notes/kanban${search}`);
	render(Page, {
		context: workspaceContext({
			value: {
				workspace: { name: 'orc-notes', repo_root: null, created_at: '', last_activity_at: null },
				sessions: testSessions,
				workflows: testWorkflows,
				reference: 'orcnotes://orc-notes'
			}
		})
	});
	await settle();
	flushSync();
}

const columnTitles = () =>
	screen
		.getAllByRole('heading', { level: 2 })
		.map((h) => [...h.querySelectorAll('span')].map((part) => part.textContent?.trim()).join(' '));

describe('Given entries in two workflows', () => {
	beforeEach(() => mockBackend({ entries: () => ({ entries, fog: [] }) }));
	afterEach(() => clearMocks());

	describe('When the Kanban view renders without a workflow filter', () => {
		beforeEach(() => show(''));

		it('Then it shows one column per status group', () => {
			expect(columnTitles().map((t) => t?.replace(/ \d+$/, ''))).toEqual([
				'To do',
				'In progress',
				'Waiting',
				'Done'
			]);
		});

		it('Then no card can be dragged', () => {
			const cards = screen.getAllByRole('link');

			expect(cards.every((card) => card.getAttribute('draggable') === 'false')).toBe(true);
		});
	});

	describe('When the workflow filter is work', () => {
		beforeEach(() => show('?workflow=work'));

		it("Then the columns are work's statuses in order", () => {
			expect(columnTitles().map((t) => t?.replace(/ \d+$/, ''))).toEqual([
				'todo',
				'doing',
				'needs-human',
				'done'
			]);
		});
	});
});
