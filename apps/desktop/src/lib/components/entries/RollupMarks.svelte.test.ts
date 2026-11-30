// What's inside an entry, rolled up beside its status (FR-040).
import { fireEvent, render, screen } from '@testing-library/svelte';
import { flushSync } from 'svelte';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import type { Rollup } from '$lib/api';
import RollupMarks from './RollupMarks.svelte';

// e4 holds seven entries at any depth: two done, e33 and e40 waiting on
// you, one open fog, and one blocked.
afterEach(() => localStorage.clear());

const rollup: Rollup = {
	waiting: [
		{ id: 'e33', title: 'Pick a design treatment', parent: 'e12' },
		{ id: 'e40', title: 'Name the release', parent: 'e4' }
	],
	done: 2,
	total: 7,
	open_fog: 1,
	blocked: 1
};

describe("Given e4's roll-up with e33 and e40 waiting on you inside", () => {
	beforeEach(() => {
		localStorage.setItem('orcnotes.view.orc-notes', 'map');
		render(RollupMarks, { props: { rollup, workspace: 'orc-notes', entry: 'e4' } });
		flushSync();
	});

	it('Then it shows 2 waiting on you, in the accent mark', () => {
		const mark = screen.getByRole('button', { name: '2 waiting on you inside e4' });

		expect([mark.classList.contains('waiting'), mark.textContent?.trim()]).toEqual([true, '2']);
	});

	it('Then it shows 2 of 7 inside done, quietly', () => {
		expect(document.querySelector('.quiet .done')?.textContent).toBe('2/7');
	});

	describe('When the waiting mark is pressed', () => {
		beforeEach(async () => {
			await fireEvent.click(screen.getByRole('button', { name: '2 waiting on you inside e4' }));
			flushSync();
		});

		it('Then it lists each, opening the entry through its place on the map it is in', () => {
			const links = [...document.querySelectorAll<HTMLAnchorElement>('.list a')];

			expect(links.map((a) => [a.textContent, a.getAttribute('href'), a.dataset.via])).toEqual([
				[
					'e33Pick a design treatment',
					'/w/orc-notes/entry/e33',
					'/w/orc-notes/map/entry/e12?focus=e33'
				],
				['e40Name the release', '/w/orc-notes/entry/e40', '/w/orc-notes/map/entry/e4?focus=e40']
			]);
		});

		it("Then each item is the entry's place, for the trail back", () => {
			expect(
				[...document.querySelectorAll<HTMLElement>('.list .item')].map((i) => i.dataset.place)
			).toEqual(['orc-notes/e33', 'orc-notes/e40']);
		});
	});

	describe('When the waiting mark is pressed and then Esc', () => {
		beforeEach(async () => {
			await fireEvent.click(screen.getByRole('button', { name: '2 waiting on you inside e4' }));
			flushSync();
			await fireEvent.keyDown(window, { key: 'Escape' });
			flushSync();
		});

		it('Then the list closes', () => {
			expect(document.querySelector('.list')).toBeNull();
		});
	});
});

describe('Given the roll-up on a Kanban card, which is one link', () => {
	beforeEach(() => {
		render(RollupMarks, {
			props: { rollup, workspace: 'orc-notes', entry: 'e4', interactive: false }
		});
		flushSync();
	});

	it('Then the waiting count shows with no button, naming each in its tooltip', () => {
		const mark = document.querySelector<HTMLElement>('.waiting')!;

		expect([mark.tagName, mark.title]).toEqual([
			'SPAN',
			'2 waiting on you inside e4:\ne33 Pick a design treatment\ne40 Name the release'
		]);
	});
});

describe('Given the roll-up on a list row, in a workspace shown as the list', () => {
	beforeEach(async () => {
		localStorage.setItem('orcnotes.view.orc-notes', 'list');
		render(RollupMarks, {
			props: {
				rollup,
				workspace: 'orc-notes',
				entry: 'e4',
				insideHref: '/w/orc-notes/list?parent=e4'
			}
		});
		flushSync();
		await fireEvent.click(screen.getByRole('button', { name: '2 waiting on you inside e4' }));
		flushSync();
	});

	it("Then its done of total opens the list of e4's children, a level inside it", () => {
		expect(screen.getByRole('link', { name: /show what's inside e4$/ }).getAttribute('href')).toBe(
			'/w/orc-notes/list?parent=e4'
		);
	});

	it('Then each waiting entry opens through the list, where Back lands on its row', () => {
		expect(
			[...document.querySelectorAll<HTMLAnchorElement>('.list a')].map((a) => a.dataset.via)
		).toEqual(['/w/orc-notes/list', '/w/orc-notes/list']);
	});
});
