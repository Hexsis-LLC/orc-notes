import { render, screen, within } from '@testing-library/svelte';
import { flushSync } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { EntrySummary, Filter } from '$lib/api';
import { clearMocks, mockBackend } from '$lib/api/testing';
import { workspaceContext } from '$lib/components/workspace/context';
import { currentView } from '$lib/nav/current.svelte';
import { settle, summary, testSessions, testWorkflows } from '$lib/testing/entries';
import Page from './+page.svelte';

const state = vi.hoisted(() => ({
	workspace: 'orc-notes',
	url: new URL('http://app/w/orc-notes/list')
}));
vi.mock('$app/state', () => ({
	page: {
		get params() {
			return { workspace: state.workspace };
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
	state.url = new URL(`http://app/w/orc-notes/list${search}`);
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

describe('Given e8 and e9 inside e7, which is inside e6', () => {
	const nested: EntrySummary[] = [
		summary('e6', { status_group: 'in_progress', title: 'Desktop app track' }),
		summary('e7', { status_group: 'in_progress', title: 'Build the map', parent: 'e6' }),
		summary('e8', { status_group: 'todo', title: 'Draw the dots', parent: 'e7' }),
		summary('e9', { status_group: 'todo', title: 'Hide the key', parent: 'e7' })
	];

	beforeEach(() => {
		mockBackend({
			entries: ({ filter }) => {
				const parent = (filter as Filter).parent;
				return { entries: parent ? nested.filter((e) => e.parent === parent) : nested, fog: [] };
			}
		});
	});

	afterEach(() => clearMocks());

	describe("When the list shows e7's children", () => {
		beforeEach(async () => {
			show('?parent=e7');
			await settle();
			flushSync();
		});

		it('Then the breadcrumb is the lineage up from e7, a level inside the list', () => {
			expect(currentView.crumbs.map((c) => [c.id ?? c.label, c.href])).toEqual([
				['orc-notes', '/w/orc-notes'],
				['List', '/w/orc-notes/list'],
				['e6', '/w/orc-notes/list?parent=e6'],
				['e7', undefined]
			]);
		});

		it("Then each row's parent label steps into e7's children", () => {
			const label = within(screen.getByText('Draw the dots').closest('li')!).getByRole('link', {
				name: 'in e7'
			});

			expect(label.getAttribute('href')).toBe('/w/orc-notes/list?parent=e7');
		});
	});
});

// desktop-layout-linux FR-022: an empty list says which of three cases it is.
describe('Given a workspace with no entries', () => {
	beforeEach(async () => {
		mockBackend({ entries: () => ({ entries: [], fog: [] }) });
		show('');
		await settle();
		flushSync();
	});

	afterEach(() => clearMocks());

	it('Then the list says the workspace has none yet', () => {
		expect(screen.getByText('No entries in this workspace yet.')).toBeTruthy();
	});
});

describe('Given a workspace whose every entry is done', () => {
	beforeEach(async () => {
		mockBackend({
			entries: ({ filter }) => ({
				entries: (filter as Filter).all ? [summary('e4', { status_group: 'done' })] : [],
				fog: []
			})
		});
		show('');
		await settle();
		flushSync();
	});

	afterEach(() => clearMocks());

	it('Then the list says every entry is done', () => {
		expect(screen.getByText('Every entry here is done.')).toBeTruthy();
	});

	it('Then it links to the list with done entries shown', () => {
		expect(screen.getByRole('link', { name: 'Show done entries' }).getAttribute('href')).toContain(
			'all=true'
		);
	});
});

describe('Given entries that a filter the person set matches none of', () => {
	beforeEach(async () => {
		mockBackend({
			entries: ({ filter }) => ({ entries: (filter as Filter).text ? [] : all, fog: [] })
		});
		show('?text=nothing-like-this');
		await settle();
		flushSync();
	});

	afterEach(() => clearMocks());

	it('Then the list says no entries match the filters', () => {
		expect(screen.getByText('No entries match these filters.')).toBeTruthy();
	});

	it('Then it offers to clear the filters', () => {
		expect(screen.getByRole('link', { name: 'Clear the filters' })).toBeTruthy();
	});
});

describe('Given a workspace with no entries, opened with done entries shown', () => {
	beforeEach(async () => {
		mockBackend({ entries: () => ({ entries: [], fog: [] }) });
		show('?all=true');
		await settle();
		flushSync();
	});

	afterEach(() => clearMocks());

	it('Then the list says the workspace has none yet, not that filters match none', () => {
		expect(screen.getByText('No entries in this workspace yet.')).toBeTruthy();
	});
});

describe('Given a workspace with no deleted entries, opened with deleted entries shown', () => {
	beforeEach(async () => {
		mockBackend({ entries: () => ({ entries: [], fog: [] }) });
		show('?deleted=true');
		await settle();
		flushSync();
	});

	afterEach(() => clearMocks());

	it('Then the list says there are no deleted entries', () => {
		expect(screen.getByText('No deleted entries in this workspace.')).toBeTruthy();
	});
});

describe("Given another machine's workspace", () => {
	beforeEach(() => {
		state.workspace = 'orc-notes@id-omarchy';
		mockBackend({ entries: () => ({ entries: [], fog: [] }) });
	});

	afterEach(() => {
		state.workspace = 'orc-notes';
		clearMocks();
	});

	it("When the list shows a missing parent's children, then the breadcrumb names the workspace without its machine", async () => {
		show('?parent=e7');
		await settle();
		flushSync();

		expect(currentView.crumbs[0].label).toBe('orc-notes');
	});
});
