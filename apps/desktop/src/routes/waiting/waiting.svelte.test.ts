import { render, screen, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { flushSync } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { clearMocks, mockBackend } from '$lib/api/testing';
import { exactTime } from '$lib/format/time';
import { resolveWhereWritten, settle, summary, testSessions } from '$lib/testing/entries';
import Page from './+page.svelte';

const goto = vi.hoisted(() => vi.fn());
vi.mock('$app/navigation', () => ({ goto }));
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

// orc-notes here and Omarchy's own orc-notes, each with an entry e1 waiting
// on the human (sync-service FR-030, AC-026).
describe('Given an entry waiting on you here and one in a workspace of the same name on Omarchy', () => {
	const omarchy = { id: 'id-omarchy', name: 'Omarchy' };
	const both = {
		total: 2,
		workspaces: [
			{
				workspace: 'orc-notes',
				entries: [summary('e1', { ...asked, title: 'Ask here', updated_at: hours(2) })],
				machine: null,
				read_only: false
			},
			{
				workspace: 'orc-notes',
				entries: [summary('e1', { ...asked, title: 'Ask on Omarchy', updated_at: hours(1) })],
				machine: omarchy,
				read_only: true
			}
		]
	};
	let reads: Record<string, unknown>[];

	afterEach(() => clearMocks());

	describe('When Waiting on you opens', () => {
		beforeEach(async () => {
			reads = [];
			mockBackend({
				waiting_on_you: () => both,
				workspace,
				entry: (args) => {
					reads.push(args);
					return entry(args);
				},
				human_note: humanNote
			});
			render(Page);
			await settle();
			flushSync();
		});

		it("Then Omarchy's group is labelled with its machine", () => {
			const headings = screen.getAllByRole('heading', { level: 2 }).map((h) => h.textContent);
			expect(headings.some((h) => h?.includes('On Omarchy, read-only'))).toBe(true);
		});

		it('Then both entries show', () => {
			expect(screen.getAllByRole('heading', { level: 3 }).map((h) => h.textContent)).toEqual([
				'Ask here',
				'Ask on Omarchy'
			]);
		});

		it("Then Omarchy's entry is read from its copy", () => {
			expect(reads.map((args) => args.machine ?? null)).toEqual([null, omarchy.id]);
		});

		it("Then Omarchy's item opens its entry under Omarchy's routes", () => {
			const link = within(screen.getByRole('article', { name: 'Ask on Omarchy' })).getByRole(
				'link',
				{ name: 'Ask on Omarchy' }
			);
			expect(link.getAttribute('href')).toBe(`/m/${omarchy.id}/w/orc-notes/entry/e1`);
		});
	});
});

// A shared workspace's one group, holding each machine's e1 (sync-service
// FR-064): a link means the machine whose note it's in (issue #325).
describe("Given one group with this machine's e1 and Omarchy's, whose notes each link to e2", () => {
	const omarchy = { id: 'id-omarchy', name: 'Omarchy' };
	const here = { id: 'id-mac', name: 'Mac' };
	const part = { workspace: 'orc-notes', as_of: null, stopped: null };

	beforeEach(async () => {
		goto.mockReset();
		mockBackend({
			waiting_on_you: () => ({
				total: 2,
				workspaces: [
					{
						workspace: 'orc-notes',
						machine: here,
						read_only: false,
						parts: [
							{ ...part, machine: here, read_only: false },
							{ ...part, machine: omarchy, read_only: true }
						],
						not_here_yet: 0,
						entries: [
							summary('e1', {
								...asked,
								title: 'Ask here',
								has_human_note: true,
								workspace: 'orc-notes',
								machine: here,
								read_only: false
							}),
							summary('e1', {
								...asked,
								title: 'Ask on Omarchy',
								has_human_note: true,
								workspace: 'orc-notes',
								machine: omarchy,
								read_only: true
							})
						]
					}
				]
			}),
			workspace,
			entry,
			human_note: () => ({
				entry: 'e1',
				version: 1,
				human_note: 'See [the plan](orcnotes://orc-notes/entry/e2).'
			}),
			resolve_reference: resolveWhereWritten
		});
		render(Page);
		await settle();
		flushSync();
	});

	afterEach(() => clearMocks());

	it.each([
		["Omarchy's", 'Ask on Omarchy', '/m/id-omarchy/w/orc-notes/entry/e2'],
		["this machine's", 'Ask here', '/w/orc-notes/entry/e2']
	])('When the link in %s note is followed, then it opens there', async (_, title, opens) => {
		const item = screen.getByRole('article', { name: title });
		await userEvent.click(within(item).getByRole('link', { name: 'the plan' }));
		await settle();

		expect(goto.mock.calls.map(([route]) => route)).toEqual([opens]);
	});
});

describe('Given e1 waiting 2 days with a near deadline, and e2 waiting 3 hours past its deadline', () => {
	const ago = (ms: number) => new Date(Date.now() - ms).toISOString();
	const hour = 60 * 60_000;
	const e1Since = ago(49 * hour);
	const timed = {
		total: 2,
		workspaces: [
			{
				workspace: 'orc-notes',
				entries: [
					{
						...summary('e1', { ...asked, title: 'Near ask', updated_at: ago(hour) }),
						waiting_since: e1Since,
						deadline_at: ago(-5.5 * hour),
						deadline_state: 'near' as const
					},
					{
						...summary('e2', { ...asked, title: 'Late ask', updated_at: ago(2 * hour) }),
						waiting_since: ago(3.5 * hour),
						deadline_at: ago(24.5 * hour),
						deadline_state: 'passed' as const
					}
				],
				machine: null,
				read_only: false
			}
		]
	};
	const item = (title: string) => screen.getByRole('article', { name: title });

	afterEach(() => clearMocks());

	describe('When Waiting on you opens', () => {
		beforeEach(async () => {
			mockBackend({ waiting_on_you: () => timed, workspace, entry, human_note: humanNote });
			render(Page);
			await settle();
			flushSync();
		});

		it('Then each item shows how long it has waited', () => {
			const ages = ['Near ask', 'Late ask'].map(
				(title) => item(title).querySelector('.waited')!.firstChild!.textContent
			);
			expect(ages).toEqual(['Waiting 2 days', 'Waiting 3 hours']);
		});

		it('Then the age gives assistive technology the exact local time it began', () => {
			expect(item('Near ask').querySelector('.waited .visually-hidden')!.textContent).toBe(
				`, since ${exactTime(e1Since)}`
			);
		});

		it('Then the near deadline reads as due, marked near', () => {
			const deadline = item('Near ask').querySelector<HTMLElement>('.deadline')!;
			expect([deadline.firstChild!.textContent, deadline.dataset.state]).toEqual([
				'Due in 5 hours',
				'near'
			]);
		});

		it('Then the passed deadline reads as overdue, marked passed', () => {
			const deadline = item('Late ask').querySelector<HTMLElement>('.deadline')!;
			expect([deadline.firstChild!.textContent, deadline.dataset.state]).toEqual([
				'Overdue by 1 day',
				'passed'
			]);
		});
	});
});

// With the view open and no data change, a later deadline takes the near
// style once it comes within the workspace's warning (review cycle 1,
// BUG-002).
describe('Given e1 waiting with a deadline three days away under a two-day warning', () => {
	const day = 24 * 60 * 60_000;
	const item = () => screen.getByRole('article', { name: 'Later ask' });

	afterEach(() => {
		clearMocks();
		vi.useRealTimers();
	});

	describe('When Waiting on you stays open a day and a half with no data change', () => {
		beforeEach(async () => {
			vi.useFakeTimers();
			const now = Date.now();
			const later = {
				total: 1,
				workspaces: [
					{
						workspace: 'orc-notes',
						entries: [
							{
								...summary('e1', { ...asked, title: 'Later ask' }),
								waiting_since: new Date(now - 60_000).toISOString(),
								deadline_at: new Date(now + 3 * day).toISOString(),
								deadline_state: 'later' as const,
								deadline_near_at: new Date(now + day).toISOString()
							}
						],
						machine: null,
						read_only: false
					}
				]
			};
			mockBackend({ waiting_on_you: () => later, workspace, entry, human_note: humanNote });
			render(Page);
			const settled = settle();
			await vi.advanceTimersByTimeAsync(10);
			await settled;
			await vi.advanceTimersByTimeAsync(1.5 * day);
			flushSync();
		});

		it('Then its deadline is marked near', () => {
			expect(item().querySelector<HTMLElement>('.deadline')!.dataset.state).toBe('near');
		});
	});
});
