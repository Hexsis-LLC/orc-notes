import { render, screen, within } from '@testing-library/svelte';
import { flushSync } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { EntrySummary, Filter } from '$lib/api';
import { clearMocks, mockBackend } from '$lib/api/testing';
import { workspaceContext } from '$lib/components/workspace/context';
import { settle, summary, testSessions, testWorkflows } from '$lib/testing/entries';
import Page from './+page.svelte';

const state = vi.hoisted(() => ({ url: new URL('http://app/w/or-notes/list') }));
vi.mock('$app/state', () => ({
	page: {
		get params() {
			return { workspace: 'or-notes' };
		},
		get url() {
			return state.url;
		}
	}
}));
vi.mock('$app/navigation', () => ({ goto: vi.fn() }));

const all: EntrySummary[] = [
	summary('e1', { status_group: 'todo', title: 'Write the plan' }),
	summary('e2', { status_group: 'in_progress', title: 'Build the list' }),
	summary('e3', {
		status_group: 'waiting',
		status: 'needs-human',
		needs_human: true,
		has_human_note: true,
		title: 'Pick a design'
	}),
	summary('e4', { status_group: 'done', title: 'Scaffold the app' }),
	summary('e5', { status_group: 'todo', deleted: true, title: 'Try a sync service' })
];

// The backend's filtering: done only with all, deleted only with deleted.
function entriesFor(filter: Filter) {
	return all.filter((e) =>
		filter.deleted ? e.deleted : !e.deleted && (filter.all || e.status_group !== 'done')
	);
}

function show(search: string) {
	state.url = new URL(`http://app/w/or-notes/list${search}`);
	render(Page, {
		context: workspaceContext({
			value: {
				workspace: { name: 'or-notes', repo_root: null, created_at: '', last_activity_at: null },
				sessions: testSessions,
				workflows: testWorkflows,
				reference: 'ornotes://or-notes'
			}
		})
	});
}

const groupTitles = () =>
	screen
		.getAllByRole('heading', { level: 2 })
		.map((h) => [...h.querySelectorAll('span')].map((part) => part.textContent?.trim()).join(' '));

describe('Given entries in each status group, a done one, and a deleted one', () => {
	beforeEach(() => {
		mockBackend({
			entries: ({ filter }) => ({ entries: entriesFor(filter as Filter), fog: [] }),
			human_note: ({ entry }) => ({
				entry,
				version: 2,
				human_note: '## Pick **one** design.\n\nMore.'
			})
		});
	});

	afterEach(() => clearMocks());

	describe('When the workspace opens in the list view', () => {
		beforeEach(async () => {
			show('');
			await settle();
			flushSync();
		});

		it('Then the groups are to do, in progress, then waiting, each with its count', () => {
			expect(groupTitles().slice(1)).toEqual(['To do 1', 'In progress 1', 'Waiting 1']);
		});

		it('Then the done entry is absent', () => {
			expect(screen.queryByText('Scaffold the app')).toBeNull();
		});

		it('Then the deleted entry is absent', () => {
			expect(screen.queryByText('Try a sync service')).toBeNull();
		});

		it('Then the entry needing you leads the list with its human note', () => {
			const band = screen.getByRole('region', { name: /Waiting on you/ });

			expect(within(band).getByText('Pick one design.')).toBeTruthy();
		});

		it("Then a row shows the entry's ID, status, workflow, session, and last change", () => {
			const row = screen.getByText('Write the plan').closest('li')!;

			expect(row.textContent?.replace(/\s+/g, ' ')).toMatch(
				/e1 Write the plan .*todo work orchestrator 1h/
			);
		});
	});

	describe('When the all filter is on', () => {
		beforeEach(async () => {
			show('?all=true');
			await settle();
			flushSync();
		});

		it('Then the done group appears', () => {
			expect(groupTitles()).toContain('Done 1');
		});
	});
});
