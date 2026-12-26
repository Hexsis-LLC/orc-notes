import { fireEvent, render, screen } from '@testing-library/svelte';
import { flushSync } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { LogLine, SessionLogPage } from '$lib/api';
import { type Backend, clearMocks, emitDataChanged, mockBackend } from '$lib/api/testing';
import { settle } from '$lib/testing/entries';
import { testPage } from '$lib/testing/page.svelte';
import Page from './+page.svelte';

vi.mock('$app/state', async () => ({
	page: (await import('$lib/testing/page.svelte')).testPage
}));

const minutesAgo = (m: number) => new Date(Date.now() - m * 60_000).toISOString();
const line = (row: number, text: string, entries: string[] = []): LogLine => ({
	row,
	text,
	written_at: minutesAgo(60 - row * 10),
	entries
});

// Session s1's three lines, newest first; the second names e2.
const three = [
	line(3, 'Merged the pull request.'),
	line(2, 'Asked the owner about e2.', ['e2']),
	line(1, 'Started the session.')
];

let backend: Backend;

const texts = () =>
	screen.getAllByRole('listitem').map((li) => li.querySelector('.text')!.textContent);

/** Shows session `session`'s Log tab, as the route would. */
function at(session: string) {
	testPage.params = { workspace: 'ws', session };
	testPage.url = new URL(`http://app/w/ws/session/${session}/log`);
}

describe('Given session s1 with three log lines, the second naming e2', () => {
	beforeEach(async () => {
		at('s1');
		backend = mockBackend({ session_log: () => ({ lines: three, next_before: null }) });
		render(Page);
		await settle();
		flushSync();
	});

	afterEach(() => clearMocks());

	describe("When s1's Log tab renders", () => {
		it('Then the lines show newest first', () => {
			expect(texts()).toEqual([
				'Merged the pull request.',
				'Asked the owner about e2.',
				'Started the session.'
			]);
		});

		it('Then each line shows its time', () => {
			expect(
				screen.getAllByRole('listitem').map((li) => li.querySelector('time')!.textContent)
			).toEqual(['30m ago', '40m ago', '50m ago']);
		});

		it("Then the heading's session name links to its Overview", () => {
			expect(
				screen.getByRole('heading', { level: 2 }).querySelector('a')?.getAttribute('href')
			).toBe('/w/ws/session/s1/overview');
		});

		it("Then e2 links to e2's detail", () => {
			expect(screen.getByRole('link', { name: 'e2' }).getAttribute('href')).toBe('/w/ws/entry/e2');
		});

		it('Then the tab holds no control that changes a line', () => {
			expect(screen.queryAllByRole('button').length + screen.queryAllByRole('textbox').length).toBe(
				0
			);
		});
	});

	describe('When another connection adds a fourth line', () => {
		beforeEach(async () => {
			backend.set({
				session_log: () => ({
					lines: [line(4, 'Closed the review.'), ...three],
					next_before: null
				})
			});
			await emitDataChanged();
			await settle();
			flushSync();
		});

		it('Then the new line shows first without a refresh', () => {
			expect(texts()[0]).toBe('Closed the review.');
		});
	});
});

describe("Given s1's Log tab on screen", () => {
	beforeEach(async () => {
		at('s1');
		backend = mockBackend({ session_log: () => ({ lines: three, next_before: null }) });
		render(Page);
		await settle();
		flushSync();
	});

	afterEach(() => clearMocks());

	describe('When the page moves to session s2, whose read fails', () => {
		beforeEach(async () => {
			backend.set({
				session_log: () => {
					throw { code: 'SESSION_NOT_FOUND', message: 'No session s2 in ws.', details: null };
				}
			});
			at('s2');
			await settle();
			flushSync();
		});

		it("Then it shows s2's error under s2's heading, and none of s1's lines", () => {
			expect([
				screen.getByRole('heading', { level: 2 }).textContent,
				screen.queryAllByRole('listitem').length,
				screen.getByText(/No session s2 in ws\./) !== null
			]).toEqual(['s2 log', 0, true]);
		});
	});

	describe('When a live read then fails', () => {
		beforeEach(async () => {
			backend.set({
				session_log: () => {
					throw { code: 'IO', message: 'The database is busy.', details: null };
				}
			});
			await emitDataChanged();
			await settle();
			flushSync();
		});

		it('Then it says the read failed above the lines it read before', () => {
			expect([
				screen.getByText(/Couldn't read the latest: The database is busy\./) !== null,
				texts().length
			]).toEqual([true, 3]);
		});
	});
});

describe("Given s1's Log tab showing its first page, with older lines to load", () => {
	let release: () => void;

	beforeEach(async () => {
		at('s1');
		backend = mockBackend({ session_log: () => ({ lines: three, next_before: 1 }) });
		render(Page);
		await settle();
		flushSync();
	});

	afterEach(() => clearMocks());

	/** The first page answers, and an older page fails with "The database is busy." */
	function olderFails() {
		backend.set({
			session_log: (args) => {
				if (args.before == null) return { lines: three, next_before: 1 };
				throw { code: 'IO', message: 'The database is busy.', details: null };
			}
		});
	}

	describe('When an older page fails', () => {
		beforeEach(async () => {
			olderFails();
			await fireEvent.click(screen.getByRole('button', { name: 'Load more' }));
			await settle();
			flushSync();
		});

		it('Then the latest read is not said to have failed', () => {
			expect(screen.queryByText(/Couldn't read the latest/)).toBeNull();
		});

		it('Then the end of the list says the older lines failed to load, and offers to try again', () => {
			expect([
				screen.getByText(/Couldn't load older lines: The database is busy\./) !== null,
				screen.getByRole('button', { name: 'Try again' }) !== null
			]).toEqual([true, true]);
		});
	});

	describe('When an older page fails, and then the page moves to session s2', () => {
		beforeEach(async () => {
			olderFails();
			await fireEvent.click(screen.getByRole('button', { name: 'Load more' }));
			await settle();
			backend.set({ session_log: () => ({ lines: [line(9, 'Started s2.')], next_before: null }) });
			at('s2');
			await settle();
			flushSync();
		});

		it("Then s1's error is gone", () => {
			expect(screen.queryByText(/The database is busy/)).toBeNull();
		});
	});

	describe('When an older page of s1 is still loading as the page moves to s2, and then it arrives', () => {
		beforeEach(async () => {
			backend.set({
				session_log: (args) => {
					if (args.session === 's2') return { lines: [line(9, 'Started s2.')], next_before: 5 };
					if (args.before == null) return { lines: three, next_before: 1 };
					return new Promise((resolve) => {
						release = () => resolve({ lines: [line(0, 'Older s1 line.')], next_before: null });
					});
				}
			});
			await fireEvent.click(screen.getByRole('button', { name: 'Load more' }));
			at('s2');
			await settle();
			release();
			await settle();
			flushSync();
		});

		it('Then nothing from it shows in s2, which can still load its own older lines', () => {
			expect([texts(), screen.getByRole('button', { name: 'Load more' }) !== null]).toEqual([
				['Started s2.'],
				true
			]);
		});
	});
});

/** Older lines of s1 may have been removed (prune-old-work FR-019). */
describe("Given s1's log, whose lines from 30 days ago and before may have been removed", () => {
	const removed_before = minutesAgo(30 * 24 * 60);
	const said = /Older lines may have been removed\. A line goes after 30 days, once a retro/;

	beforeEach(() => at('s1'));
	afterEach(() => clearMocks());

	/** Shows the Log tab, reading `page` first and `older` before it. */
	async function show(page: SessionLogPage, older?: SessionLogPage) {
		mockBackend({ session_log: (args) => (args.before == null ? page : older!) });
		render(Page);
		await settle();
		flushSync();
	}

	it('When the tab shows its lines, then the end says so, and not that the record starts there', async () => {
		await show({ lines: three, next_before: null, removed_before });
		expect([
			screen.queryByText(said) !== null,
			screen.queryByText('The start of the record.')
		]).toEqual([true, null]);
	});

	it("When no line is left, then it says so, and not that the session hasn't logged anything", async () => {
		await show({ lines: [], next_before: null, removed_before });
		expect([
			screen.queryByText(said) !== null,
			screen.queryByText("This session hasn't logged anything yet.")
		]).toEqual([true, null]);
	});

	describe('When the last page loads after the first', () => {
		beforeEach(async () => {
			await show(
				{ lines: three, next_before: 1 },
				{ lines: [line(0, 'An older line.')], next_before: null, removed_before }
			);
		});

		it('Then the end says so only once it shows', async () => {
			const before = screen.queryByText(said);
			await fireEvent.click(screen.getByRole('button', { name: 'Load more' }));
			await settle();
			flushSync();
			expect([before, screen.queryByText(said) !== null]).toEqual([null, true]);
		});
	});
});

describe("Given s1's log, none of which can have been removed", () => {
	beforeEach(() => at('s1'));
	afterEach(() => clearMocks());

	it('When the tab shows its lines, then the end is the start of the record', async () => {
		mockBackend({ session_log: () => ({ lines: three, next_before: null }) });
		render(Page);
		await settle();
		flushSync();
		expect(screen.queryByText('The start of the record.')).not.toBeNull();
	});
});
