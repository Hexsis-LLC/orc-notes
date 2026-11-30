import { fireEvent, render, screen } from '@testing-library/svelte';
import { flushSync } from 'svelte';
import { beforeEach, describe, expect, it } from 'vitest';
import type { Crumb } from '$lib/nav/current.svelte';
import Crumbs from './Crumbs.svelte';

// e51 inside e50 inside e4 inside e1, on the workspace map.
const crumbs: Crumb[] = [
	{ label: 'orc-notes', href: '/w/orc-notes' },
	{
		label: 'Map',
		href: '/w/orc-notes/map?focus=e1',
		place: { key: 'orc-notes/e1', label: 'e1, Root' }
	},
	{ id: 'e1', label: 'Root', href: '/w/orc-notes/map/entry/e1?focus=e4' },
	{ id: 'e4', label: 'Desktop app track', href: '/w/orc-notes/map/entry/e4?focus=e50' },
	{ id: 'e50', label: 'Native traffic lights', href: '/w/orc-notes/map/entry/e50?focus=e51' },
	{ id: 'e51', label: 'Measure the band' }
];

const shown = () =>
	[...document.querySelectorAll('nav > .crumb, .crumb')].map((c) => c.textContent?.trim());

describe('Given a lineage six levels deep', () => {
	beforeEach(() => {
		render(Crumbs, {
			props: { crumbs },
			target: document.body.appendChild(document.createElement('nav'))
		});
		flushSync();
	});

	it('Then the first crumb and the last two show, with the middle folded', () => {
		expect([shown(), screen.getByRole('button', { name: '3 more levels' }) !== null]).toEqual([
			['orc-notes', 'e50Native traffic lights', 'e51Measure the band'],
			true
		]);
	});

	it('Then the last crumb is the current page and links nowhere', () => {
		expect(document.querySelector('[aria-current="page"]')?.tagName).toBe('SPAN');
	});

	it('Then going up to e50 highlights the card of e51 there', () => {
		const e50 = screen.getByRole('link', { name: /e50/ });

		expect(e50.getAttribute('href')).toBe('/w/orc-notes/map/entry/e50?focus=e51');
	});

	describe('When the folded levels are opened', () => {
		beforeEach(async () => {
			await fireEvent.click(screen.getByRole('button', { name: '3 more levels' }));
			flushSync();
		});

		it('Then the menu lists them, each going up to its level', () => {
			expect(screen.getAllByRole('menuitem').map((m) => m.getAttribute('href'))).toEqual([
				'/w/orc-notes/map?focus=e1',
				'/w/orc-notes/map/entry/e1?focus=e4',
				'/w/orc-notes/map/entry/e4?focus=e50'
			]);
		});

		it("Then the Map item names the place it'll highlight", () => {
			expect(screen.getAllByRole('menuitem')[0].dataset.showPlace).toBe('orc-notes/e1');
		});
	});

	describe('When the folded levels are opened and then Esc is pressed', () => {
		beforeEach(async () => {
			await fireEvent.click(screen.getByRole('button', { name: '3 more levels' }));
			flushSync();
			await fireEvent.keyDown(screen.getAllByRole('menuitem')[0], { key: 'Escape' });
			flushSync();
		});

		it('Then the menu closes, and its button has focus', () => {
			expect([
				screen.queryAllByRole('menuitem').length,
				document.activeElement?.textContent?.trim()
			]).toEqual([0, '…']);
		});
	});
});

describe("Given a lineage six levels deep, with its folded levels' menu", () => {
	const items = () => screen.getAllByRole('menuitem');
	const focused = () => items().indexOf(document.activeElement as HTMLElement);

	beforeEach(async () => {
		render(Crumbs, {
			props: { crumbs },
			target: document.body.appendChild(document.createElement('nav'))
		});
		flushSync();
		await fireEvent.click(screen.getByRole('button', { name: '3 more levels' }));
		flushSync();
	});

	it('When it opens, then its first item has focus', () => {
		expect(focused()).toBe(0);
	});

	describe('When Down is pressed twice', () => {
		beforeEach(async () => {
			await fireEvent.keyDown(document.activeElement!, { key: 'ArrowDown' });
			await fireEvent.keyDown(document.activeElement!, { key: 'ArrowDown' });
			flushSync();
		});

		it('Then the third item has focus', () => {
			expect(focused()).toBe(2);
		});
	});

	describe('When Up is pressed on the first item', () => {
		beforeEach(async () => {
			await fireEvent.keyDown(document.activeElement!, { key: 'ArrowUp' });
			flushSync();
		});

		it('Then focus wraps to the last item', () => {
			expect(focused()).toBe(2);
		});
	});

	describe('When End, then Home, is pressed', () => {
		let afterEnd: number;

		beforeEach(async () => {
			await fireEvent.keyDown(document.activeElement!, { key: 'End' });
			flushSync();
			afterEnd = focused();
			await fireEvent.keyDown(document.activeElement!, { key: 'Home' });
			flushSync();
		});

		it('Then End goes to the last item and Home to the first', () => {
			expect([afterEnd, focused()]).toEqual([2, 0]);
		});
	});
});

describe('Given a lineage whose folded levels hold an entry waiting on you', () => {
	beforeEach(() => {
		const waiting: Crumb[] = crumbs.map((c) =>
			c.id === 'e1' ? { ...c, waiting: 1 } : c.id === 'e4' ? { ...c, waiting: 1 } : c
		);
		render(Crumbs, {
			props: { crumbs: waiting },
			target: document.body.appendChild(document.createElement('nav'))
		});
		flushSync();
	});

	it('Then the "…" shows it, so a folded branch never hides what waits on you', () => {
		expect(screen.getByRole('button', { name: '3 more levels, 1 waiting on you' })).toBeTruthy();
	});
});

describe("Given e4's crumb with 2 waiting on you inside", () => {
	beforeEach(() => {
		render(Crumbs, {
			props: {
				crumbs: [
					{ label: 'orc-notes', href: '/w/orc-notes' },
					{ id: 'e4', label: 'Desktop app track', href: '/w/orc-notes/map/entry/e4', waiting: 2 },
					{ id: 'e50', label: 'Native traffic lights' }
				]
			},
			target: document.body.appendChild(document.createElement('nav'))
		});
		flushSync();
	});

	it('Then the crumb shows 2, read out as 2 waiting on you inside', () => {
		expect(
			document.querySelector('.crumb .waiting')?.textContent?.replace(/\s+/g, ' ').trim()
		).toBe('2 waiting on you inside');
	});
});
