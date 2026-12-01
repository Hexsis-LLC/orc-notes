import { describe, expect, it } from 'vitest';
import type { Crumb } from './current.svelte';
import { chainTo, crumbsShown, entryLineage, foldCrumbs, type Link } from './lineage';

const link = (id: string, parent: string | null = null): Link => ({
	id,
	title: `Entry ${id}`,
	parent
});
// e50 inside e4 inside e1; e9 stands alone.
const entries = new Map(
	[link('e1'), link('e4', 'e1'), link('e50', 'e4'), link('e9')].map((e) => [e.id, e])
);
const shape = (crumbs: Crumb[]) => crumbs.map((c) => [c.id ?? c.label, c.href, c.place?.key]);

describe('Given e50 inside e4 inside e1', () => {
	describe('When its chain is followed', () => {
		it('Then it runs from the outermost entry down to e50', () => {
			expect(chainTo('e50', (id) => entries.get(id)).map((e) => e.id)).toEqual(['e1', 'e4', 'e50']);
		});
	});

	describe("When e50's lineage is shown on the map", () => {
		it('Then each level goes up to its map with the level below highlighted', () => {
			expect(
				shape(
					entryLineage(
						'ws',
						chainTo('e50', (id) => entries.get(id)),
						'map'
					)
				)
			).toEqual([
				['ws', '/w/ws', undefined],
				['Map', '/w/ws/map?focus=e1', 'ws/e1'],
				['e1', '/w/ws/map/entry/e1?focus=e4', 'ws/e4'],
				['e4', '/w/ws/map/entry/e4?focus=e50', 'ws/e50'],
				['e50', undefined, undefined]
			]);
		});
	});

	describe("When e50's lineage is shown from the list", () => {
		it('Then List goes back to the list with e50 highlighted', () => {
			expect(
				shape(
					entryLineage(
						'ws',
						chainTo('e50', (id) => entries.get(id)),
						'list'
					)
				).slice(0, 2)
			).toEqual([
				['ws', '/w/ws', undefined],
				['List', '/w/ws/list', 'ws/e50']
			]);
		});
	});
});

describe('Given a parent loop between e2 and e3', () => {
	it("When e3's chain is followed, then it stops instead of looping", () => {
		const loop = new Map([link('e2', 'e3'), link('e3', 'e2')].map((e) => [e.id, e]));

		expect(chainTo('e3', (id) => loop.get(id)).map((e) => e.id)).toEqual(['e2', 'e3']);
	});
});

describe('Given a breadcrumb of six crumbs', () => {
	const crumbs: Crumb[] = ['ws', 'Map', 'e1', 'e4', 'e50', 'e51'].map((label) => ({ label }));

	describe('When it is folded', () => {
		it('Then the first and the last two show, and the three between go into the menu', () => {
			const { first, hidden, last } = foldCrumbs(crumbs);

			expect([first, hidden, last].map((part) => part.map((c) => c.label))).toEqual([
				['ws'],
				['Map', 'e1', 'e4'],
				['e50', 'e51']
			]);
		});
	});
});

describe('Given a breadcrumb of four crumbs in a narrow toolbar', () => {
	const crumbs: Crumb[] = ['ws', 'Map', 'e4', 'e50'].map((label) => ({ label }));

	it('When it is folded to two, then the first and the current one show around the menu', () => {
		const { first, hidden, last } = foldCrumbs(crumbs, 2);

		expect([first, hidden, last].map((part) => part.map((c) => c.label))).toEqual([
			['ws'],
			['Map', 'e4'],
			['e50']
		]);
	});

	it('When it is folded to one, then only the current one shows after the menu', () => {
		const { first, last } = foldCrumbs(crumbs, 1);

		expect([first, last].map((part) => part.map((c) => c.label))).toEqual([[], ['e50']]);
	});
});

describe('Given breadcrumbs of different widths', () => {
	it('When each is measured, then a narrower one shows fewer crumbs, never none', () => {
		expect([600, 360, 300, 200, 120, 0].map(crumbsShown)).toEqual([4, 4, 2, 2, 1, 1]);
	});
});

describe('Given a breadcrumb of four crumbs', () => {
	it('When it is folded, then nothing goes into the menu', () => {
		const crumbs: Crumb[] = ['ws', 'Map', 'e4', 'e50'].map((label) => ({ label }));

		expect(foldCrumbs(crumbs).hidden).toEqual([]);
	});
});

describe('Given e1 with e50 waiting on you two levels inside it', () => {
	it("When e50's lineage is shown, then e1's and e4's crumbs carry the waiting count", () => {
		const waiting = { waiting: [{ id: 'e50' }] };
		const withRollup = new Map(
			[
				{ ...link('e1'), rollup: waiting },
				{ ...link('e4', 'e1'), rollup: waiting },
				link('e50', 'e4')
			].map((e) => [e.id, e])
		);
		const crumbs = entryLineage(
			'ws',
			chainTo('e50', (id) => withRollup.get(id)),
			'map'
		);

		expect(crumbs.map((c) => [c.id ?? c.label, c.waiting ?? 0])).toEqual([
			['ws', 0],
			['Map', 0],
			['e1', 1],
			['e4', 1],
			['e50', 0]
		]);
	});
});

describe('Given e50 inside e4 inside e1, shown from the list', () => {
	it("When e50's lineage is shown, then each parent opens the list of its children", () => {
		const crumbs = entryLineage(
			'ws',
			chainTo('e50', (id) => entries.get(id)),
			'list'
		);

		expect(shape(crumbs)).toEqual([
			['ws', '/w/ws', undefined],
			['List', '/w/ws/list', 'ws/e50'],
			['e1', '/w/ws/list?parent=e1', 'ws/e4'],
			['e4', '/w/ws/list?parent=e4', 'ws/e50'],
			['e50', undefined, undefined]
		]);
	});
});
