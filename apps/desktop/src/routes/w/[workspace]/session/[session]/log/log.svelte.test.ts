import { render, screen } from '@testing-library/svelte';
import { flushSync } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { LogLine } from '$lib/api';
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
});

describe("Given s1's Log tab on screen, when a live read then fails", () => {
	beforeEach(async () => {
		at('s1');
		backend = mockBackend({ session_log: () => ({ lines: three, next_before: null }) });
		render(Page);
		await settle();
		flushSync();
		backend.set({
			session_log: () => {
				throw { code: 'IO', message: 'The database is busy.', details: null };
			}
		});
		await emitDataChanged();
		await settle();
		flushSync();
	});

	afterEach(() => clearMocks());

	it('Then it says the read failed above the lines it read before', () => {
		expect([
			screen.getByText(/Couldn't read the latest: The database is busy\./) !== null,
			texts().length
		]).toEqual([true, 3]);
	});
});
