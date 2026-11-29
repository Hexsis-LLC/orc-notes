import { fireEvent, render, screen } from '@testing-library/svelte';
import { flushSync } from 'svelte';
import { beforeEach, describe, expect, it } from 'vitest';
import type { Crumb } from '$lib/nav/current.svelte';
import Crumbs from './Crumbs.svelte';

// e51 inside e50 inside e4 inside e1, on the workspace map.
const crumbs: Crumb[] = [
	{ label: 'or-notes', href: '/w/or-notes' },
	{
		label: 'Map',
		href: '/w/or-notes/map?focus=e1',
		place: { key: 'or-notes/e1', label: 'e1, Root' }
	},
	{ id: 'e1', label: 'Root', href: '/w/or-notes/map/entry/e1?focus=e4' },
	{ id: 'e4', label: 'Desktop app track', href: '/w/or-notes/map/entry/e4?focus=e50' },
	{ id: 'e50', label: 'Native traffic lights', href: '/w/or-notes/map/entry/e50?focus=e51' },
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
			['or-notes', 'e50Native traffic lights', 'e51Measure the band'],
			true
		]);
	});

	it('Then the last crumb is the current page and links nowhere', () => {
		expect(document.querySelector('[aria-current="page"]')?.tagName).toBe('SPAN');
	});

	it('Then going up to e50 highlights the card of e51 there', () => {
		const e50 = screen.getByRole('link', { name: /e50/ });

		expect(e50.getAttribute('href')).toBe('/w/or-notes/map/entry/e50?focus=e51');
	});

	describe('When the folded levels are opened', () => {
		beforeEach(async () => {
			await fireEvent.click(screen.getByRole('button', { name: '3 more levels' }));
			flushSync();
		});

		it('Then the menu lists them, each going up to its level', () => {
			expect(screen.getAllByRole('menuitem').map((m) => m.getAttribute('href'))).toEqual([
				'/w/or-notes/map?focus=e1',
				'/w/or-notes/map/entry/e1?focus=e4',
				'/w/or-notes/map/entry/e4?focus=e50'
			]);
		});

		it("Then the Map item names the place it'll highlight", () => {
			expect(screen.getAllByRole('menuitem')[0].dataset.showPlace).toBe('or-notes/e1');
		});

		describe('And then Esc is pressed', () => {
			beforeEach(async () => {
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
});
