import { fireEvent, render, screen } from '@testing-library/svelte';
import { flushSync } from 'svelte';
import { beforeEach, describe, expect, it } from 'vitest';
import { chainSession, fog, node, sessionMap } from '$lib/testing/map';
import { layoutMap } from './layout';
import MapView from './MapView.svelte';

const card = (id: string) => document.querySelector<HTMLElement>(`[data-entry="${id}"]`)!;
const lit = () => ['e1', 'e2', 'e3', 'e4'].filter((id) => card(id).classList.contains('lit'));

describe('Given AC-009 session map', () => {
	beforeEach(() => {
		render(MapView, {
			props: { layout: layoutMap(chainSession), workspace: 'ws', label: 'Session map: s1' }
		});
	});

	describe("When e2's card takes focus", () => {
		beforeEach(async () => {
			await fireEvent.focusIn(card('e2'));
			flushSync();
		});

		it('Then e1, e2, and e3 are highlighted and e4 is not', () => {
			expect(lit()).toEqual(['e1', 'e2', 'e3']);
		});
	});

	describe("When the pointer rests on e3's card", () => {
		beforeEach(async () => {
			await fireEvent.pointerEnter(card('e3'));
			flushSync();
		});

		it('Then its whole chain is highlighted', () => {
			expect(lit()).toEqual(['e1', 'e2', 'e3']);
		});
	});

	describe('When the pointer leaves the card it rested on', () => {
		beforeEach(async () => {
			await fireEvent.pointerEnter(card('e3'));
			await fireEvent.pointerLeave(card('e3'));
			flushSync();
		});

		it('Then nothing is highlighted', () => {
			expect(lit()).toEqual([]);
		});
	});

	describe('When the cards are tabbed through', () => {
		it('Then they take focus in column order', () => {
			const order = [...document.querySelectorAll('[data-entry]')].map((c) =>
				c.getAttribute('data-entry')
			);

			expect(order).toEqual(['e1', 'e4', 'e2', 'e3']);
		});
	});

	describe('When the map renders', () => {
		it("Then each card's state shows as text", () => {
			expect(card('e1').querySelector('.state')!.textContent).toBe('In progress');
		});

		it('Then e4 opens its own map', () => {
			expect(screen.getByRole('link', { name: /^e4, Entry e4/ }).getAttribute('href')).toBe(
				'/w/ws/map/entry/e4'
			);
		});

		it('Then e4 offers its detail too', () => {
			expect(screen.getByRole('link', { name: 'Open the detail of e4' }).getAttribute('href')).toBe(
				'/w/ws/entry/e4'
			);
		});

		it('Then e3, with no map of its own, opens its detail', () => {
			expect(screen.getByRole('link', { name: /^e3, Entry e3/ }).getAttribute('href')).toBe(
				'/w/ws/entry/e3'
			);
		});

		it('Then an arrow runs along each "blocked by" link', () => {
			expect(document.querySelectorAll('path.edge')).toHaveLength(2);
		});
	});
});

describe("Given a session's dismissed fog naming e9, an entry no longer on its map", () => {
	beforeEach(() => {
		const map = sessionMap(
			[node('e1')],
			[fog('f3', { entry: 'e9', resolution: 'dismissed', reason: 'gone' })]
		);
		render(MapView, {
			props: {
				layout: layoutMap(map, { showDismissed: true }),
				workspace: 'ws',
				label: 'Session map: s1'
			}
		});
	});

	describe('When the map renders', () => {
		it('Then the fog card at the end of the lane names e9', () => {
			expect(document.querySelector('.fog-card .on')!.textContent).toBe('on e9');
		});
	});
});

describe('Given e4, in progress, with e33 waiting on you two levels inside it', () => {
	beforeEach(() => {
		const map = sessionMap([
			node('e4', {
				status: 'doing',
				status_group: 'in_progress',
				children: [node('e12')],
				rollup: {
					waiting: [{ id: 'e33', title: 'Pick a design treatment', parent: 'e12' }],
					done: 1,
					total: 3,
					open_fog: 0,
					blocked: 0
				}
			})
		]);
		render(MapView, {
			props: { layout: layoutMap(map), workspace: 'ws', label: 'Session map: s1' }
		});
	});

	describe('When its card renders', () => {
		it('Then it keeps its own state, In progress', () => {
			expect(card('e4').querySelector('.state')!.textContent).toBe('In progress');
		});

		it('Then it shows 1 waiting on you inside, beside its state', () => {
			expect(
				screen.getByRole('button', { name: '1 waiting on you inside e4' }).textContent?.trim()
			).toBe('1');
		});

		it('Then its map mark shows 1 of 3 inside done', () => {
			expect(card('e4').querySelector('.opens')!.textContent?.replace(/\s/g, '')).toBe('1/3');
		});
	});
});

describe('Given a workspace map with lanes for sessions s1 and s2', () => {
	const workspaceMap = {
		scope: 'workspace' as const,
		entry: null,
		sessions: [
			{ session: 's1', entries: [node('e1')], fog: [] },
			{ session: 's2', entries: [node('e2', { session: 's2' })], fog: [] }
		]
	};

	describe('When it renders', () => {
		beforeEach(() => {
			render(MapView, {
				props: { layout: layoutMap(workspaceMap), workspace: 'ws', label: 'Workspace map: ws' }
			});
		});

		it("Then each lane's heading links to its session's Overview", () => {
			expect(
				['s1', 's2'].map((s) => screen.getByRole('link', { name: s }).getAttribute('href'))
			).toEqual(['/w/ws/session/s1/overview', '/w/ws/session/s2/overview']);
		});
	});
});
