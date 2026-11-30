import { render, screen, within } from '@testing-library/svelte';
import { flushSync } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { clearMocks, mockBackend } from '$lib/api/testing';
import { settle, summary, testSessions } from '$lib/testing/entries';
import Page from './+page.svelte';

vi.mock('$app/state', () => ({ page: { params: {}, url: new URL('http://app/waiting') } }));

const hours = (n: number) => new Date(Date.UTC(2026, 10, 28, n)).toISOString();
const asked = { status_group: 'waiting' as const, status: 'needs-human', needs_human: true };

// Three entries need the human: two in orc-notes, one in skills. Only e2 has a note.
const waiting = {
	total: 3,
	workspaces: [
		{
			workspace: 'orc-notes',
			entries: [
				summary('e1', { ...asked, title: 'Older ask', updated_at: hours(1), session: 's1' }),
				summary('e2', {
					...asked,
					title: 'Newer ask',
					updated_at: hours(5),
					session: 's1',
					has_human_note: true
				})
			]
		},
		{
			workspace: 'skills',
			entries: [
				summary('e1', {
					...asked,
					title: 'Skills ask',
					updated_at: hours(3),
					session: 's1',
					parent: 'e7'
				})
			]
		}
	]
};

const workspace = (args: Record<string, unknown>) => ({
	workspace: { name: args.workspace, repo_root: null, created_at: '', last_activity_at: null },
	sessions: testSessions,
	workflows: [],
	reference: `orcnotes://${args.workspace}`
});

const entry = (args: Record<string, unknown>) => ({
	entry: {
		...summary(String(args.entry), asked),
		body: `Body of ${args.workspace}/${args.entry}.`,
		blocked_by: [],
		related_to: [],
		created_at: hours(0)
	},
	children: [],
	blocks: [],
	fog: [],
	deleted_links: []
});

const humanNote = (args: Record<string, unknown>) => ({
	entry: args.entry,
	version: 2,
	human_note: 'Pick **one** of two designs.'
});

describe('Given entries needing the human in two workspaces', () => {
	afterEach(() => clearMocks());

	describe('When Waiting on you opens', () => {
		beforeEach(async () => {
			// Both workspaces last shown as maps.
			localStorage.setItem('orcnotes.view.orc-notes', 'map');
			localStorage.setItem('orcnotes.view.skills', 'map');
			mockBackend({
				waiting_on_you: () => waiting,
				workspace,
				entry,
				human_note: humanNote
			});
			render(Page);
			await settle();
			flushSync();
		});

		it('Then each workspace lists its entries, most recently changed first', () => {
			const groups = screen.getAllByRole('heading', { level: 2 }).map((h) => ({
				workspace: h.querySelector('a')!.textContent,
				entries: within(h.closest('section')!)
					.getAllByRole('heading', { level: 3 })
					.map((e) => e.textContent)
			}));

			expect(groups).toEqual([
				{ workspace: 'orc-notes', entries: ['Newer ask', 'Older ask'] },
				{ workspace: 'skills', entries: ['Skills ask'] }
			]);
		});

		it('Then the page shows the total', () => {
			expect(screen.getByRole('heading', { level: 1 }).nextElementSibling!.textContent).toBe('3');
		});

		it('Then an entry with a human note leads with it, its agent notes collapsed', () => {
			const item = screen.getByRole('article', { name: 'Newer ask' });

			expect({
				note: within(item).getByRole('strong').textContent,
				agentNotesOpen: item.querySelector('details')!.open
			}).toEqual({ note: 'one', agentNotesOpen: false });
		});

		it('Then an entry without a human note says so, its agent notes expanded', () => {
			const item = screen.getByRole('article', { name: 'Older ask' });

			expect({
				missing: within(item).queryByText('No human note yet.') !== null,
				agentNotesOpen: item.querySelector('details')!.open
			}).toEqual({ missing: true, agentNotesOpen: true });
		});

		it("Then each item opens its entry, through its place on its workspace's map", () => {
			const link = within(screen.getByRole('article', { name: 'Newer ask' })).getByRole('link', {
				name: 'Newer ask'
			});

			expect([link.getAttribute('href'), link.dataset.via]).toEqual([
				'/w/orc-notes/entry/e2',
				'/w/orc-notes/map?focus=e2'
			]);
		});

		it("Then a child's item goes through its parent's map", () => {
			const link = within(screen.getByRole('article', { name: 'Skills ask' })).getByRole('link', {
				name: 'Skills ask'
			});

			expect(link.dataset.via).toBe('/w/skills/map/entry/e7?focus=e1');
		});

		it('Then each item has its own copy link', () => {
			const item = screen.getByRole('article', { name: 'Newer ask' });

			expect(within(item).getByRole('button', { name: 'Copy link to e2' })).toBeTruthy();
		});

		it("Then each item is e2's place, where Back returns", () => {
			const item = screen.getByRole('article', { name: 'Newer ask' }).closest('li')!;

			expect([item.dataset.place, item.dataset.placeLabel]).toEqual([
				'orc-notes/e2',
				'e2, Newer ask'
			]);
		});
	});
});

describe('Given a workspace last shown as the list, with an entry waiting on you', () => {
	afterEach(() => {
		localStorage.clear();
		clearMocks();
	});

	describe('When Waiting on you opens', () => {
		beforeEach(async () => {
			localStorage.setItem('orcnotes.view.orc-notes', 'list');
			mockBackend({ waiting_on_you: () => waiting, workspace, entry, human_note: humanNote });
			render(Page);
			await settle();
			flushSync();
		});

		it("Then its item opens the entry through the list, where Back lands on the entry's row", () => {
			const link = within(screen.getByRole('article', { name: 'Newer ask' })).getByRole('link', {
				name: 'Newer ask'
			});

			expect(link.dataset.via).toBe('/w/orc-notes/list');
		});
	});
});

describe("Given entries needing the human, one of which can't be read", () => {
	afterEach(() => clearMocks());

	describe('When Waiting on you opens', () => {
		beforeEach(async () => {
			mockBackend({
				waiting_on_you: () => waiting,
				workspace,
				entry: (args) => {
					if (args.workspace === 'orc-notes' && args.entry === 'e1') {
						throw { code: 'ENTRY_NOT_FOUND', message: 'No entry e1 in orc-notes.', details: null };
					}
					return entry(args);
				},
				human_note: humanNote
			});
			render(Page);
			await settle();
			flushSync();
		});

		it('Then the other entries still show', () => {
			expect(
				['Newer ask', 'Skills ask'].map((name) => screen.queryByRole('article', { name }) !== null)
			).toEqual([true, true]);
		});

		it("Then the unread entry says it couldn't be read, and why", () => {
			const unread = screen.getByRole('article', { name: 'Older ask' });
			expect(unread.textContent).toContain("Couldn't read this entry: No entry e1 in orc-notes.");
		});
	});
});
