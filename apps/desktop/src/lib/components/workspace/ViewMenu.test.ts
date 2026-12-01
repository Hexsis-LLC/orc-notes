import { render, screen } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it } from 'vitest';
import ViewMenu from './ViewMenu.svelte';

const items = [
	{ id: 'list', label: 'List', icon: 'list' as const, href: '/w/orc-notes/list' },
	{ id: 'map', label: 'Map', icon: 'map' as const, href: '/w/orc-notes/map' },
	{ id: 'log', label: 'Log', icon: 'log' as const, href: '/w/orc-notes/session/s/log' }
];

describe('Given the View menu of a narrow header on the map', () => {
	beforeEach(() => {
		render(ViewMenu, { items, current: 'map' });
	});

	it('Then its button names the current tab', () => {
		expect(screen.getByRole('button', { name: 'View: Map' })).toBeTruthy();
	});

	describe('When its button is pressed', () => {
		beforeEach(async () => {
			await userEvent.click(screen.getByRole('button', { name: 'View: Map' }));
		});

		it('Then it lists every tab as a link to its view', () => {
			expect(
				screen.getAllByRole('link').map((link) => [link.textContent, link.getAttribute('href')])
			).toEqual(items.map((item) => [item.label, item.href]));
		});

		it('Then the current tab is marked as the page', () => {
			expect(screen.getByRole('link', { current: 'page' }).textContent).toBe('Map');
		});

		it('Then the button says the menu is open', () => {
			expect(screen.getByRole('button', { name: 'View: Map' }).getAttribute('aria-expanded')).toBe(
				'true'
			);
		});
	});

	describe('When Esc is pressed in the open menu', () => {
		beforeEach(async () => {
			await userEvent.click(screen.getByRole('button', { name: 'View: Map' }));
			await userEvent.keyboard('{Escape}');
		});

		it('Then the menu closes', () => {
			expect(screen.queryAllByRole('link')).toEqual([]);
		});

		it('Then its button has focus again', () => {
			expect(document.activeElement).toBe(screen.getByRole('button', { name: 'View: Map' }));
		});
	});
});
