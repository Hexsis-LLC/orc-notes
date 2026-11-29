import { describe, expect, it } from 'vitest';
import type { Group, MapResult } from '$lib/api';
import { chainSession, fog, node, sessionMap } from '$lib/testing/map';
import { cardState, chainOf, dismissedFog, geometry, layoutMap, narrows } from './layout';

const unknown = () => undefined;

describe('Given AC-009 session map', () => {
	const layout = layoutMap(chainSession);

	describe('When the layout is computed', () => {
		it('Then e1, e2, and e3 are in columns 0, 1, and 2', () => {
			expect(['e1', 'e2', 'e3'].map((id) => layout.cards[id].column)).toEqual([0, 1, 2]);
		});

		it("Then e4's card counts its two children and its fog item", () => {
			const { children, fog: fogCount, drills } = layout.cards.e4;

			expect({ children, fog: fogCount, drills }).toEqual({ children: 2, fog: 1, drills: true });
		});

		it('Then the top-level fog item sits at the end of the lane', () => {
			const f1 = layout.lanes[0].fog.find((f) => f.item.id === 'f1')!;
			const lastCardEdge = Math.max(...layout.lanes[0].cards.map((c) => c.x + c.width));

			expect({ beside: f1.beside, after: f1.x > lastCardEdge }).toEqual({
				beside: null,
				after: true
			});
		});

		it("Then e4's fog item sits beside e4's card", () => {
			const f2 = layout.lanes[0].fog.find((f) => f.item.id === 'f2')!;
			const e4 = layout.cards.e4;

			expect({ beside: f2.beside, x: f2.x, y: f2.y }).toEqual({
				beside: 'e4',
				x: e4.x + geometry.cardWidth + geometry.fogGap,
				y: e4.y
			});
		});

		it('Then an arrow runs along each "blocked by" link', () => {
			expect(layout.edges).toEqual([
				{ from: 'e1', to: 'e2' },
				{ from: 'e2', to: 'e3' }
			]);
		});

		it('Then a blocked card lines up with its blocker', () => {
			expect([layout.cards.e2.y, layout.cards.e3.y]).toEqual([
				layout.cards.e1.y,
				layout.cards.e1.y
			]);
		});

		it('Then the map has one lane with no session header', () => {
			expect(layout.lanes.map((l) => l.session)).toEqual([null]);
		});
	});

	describe("When e2's chain is found", () => {
		it('Then it holds e1, e2, and e3 but not e4', () => {
			expect([...chainOf(layout, 'e2')].sort()).toEqual(['e1', 'e2', 'e3']);
		});
	});
});

describe('Given entries in each status group', () => {
	const groupOf = (id: string): Group | undefined => ({ d1: 'done', t1: 'todo' })[id] as Group;

	describe('When card states are derived', () => {
		it.each([
			['done', { status_group: 'done' as Group, needs_human: true }],
			['you', { status_group: 'waiting' as Group, needs_human: true }],
			['in_progress', { status_group: 'in_progress' as Group }],
			['waiting', { status_group: 'waiting' as Group }],
			['ready', { status_group: 'todo' as Group, blocked_by: ['d1'] }],
			['ready', { status_group: 'todo' as Group }],
			['blocked', { status_group: 'todo' as Group, blocked_by: ['d1', 't1'] }],
			['blocked', { status_group: 'todo' as Group, blocked_by: ['x9'] }]
		])('Then the state is %s for %o', (state, extra) => {
			expect(cardState(node('e1', extra), groupOf)).toBe(state);
		});
	});
});

describe('Given a to-do entry blocked by an entry outside the map', () => {
	const map = sessionMap([node('e2', { blocked_by: ['e1'] })]);

	describe('When the blocker is done', () => {
		const layout = layoutMap(map, { groupOf: (id) => (id === 'e1' ? 'done' : undefined) });

		it('Then the card is ready and names its blocker', () => {
			const { state, outside, blockedBy } = layout.cards.e2;

			expect({ state, outside, blockedBy }).toEqual({
				state: 'ready',
				outside: ['e1'],
				blockedBy: []
			});
		});
	});

	describe("When the blocker's group isn't known", () => {
		it('Then the card is blocked', () => {
			expect(layoutMap(map, { groupOf: unknown }).cards.e2.state).toBe('blocked');
		});
	});
});

describe('Given a session with open fog f1, dismissed f2, and promoted f3', () => {
	const map = sessionMap(
		[node('e1', { fog: [fog('f4', { entry: 'e1', resolution: 'dismissed', reason: 'stale' })] })],
		[
			fog('f1'),
			fog('f2', { resolution: 'dismissed', reason: 'answered' }),
			fog('f3', { resolution: 'promoted', promoted_entry: 'e1' })
		]
	);

	describe('When the layout is computed without dismissed fog', () => {
		const layout = layoutMap(map);

		it('Then only f1 shows', () => {
			expect(layout.lanes[0].fog.map((f) => f.item.id)).toEqual(['f1']);
		});

		it("Then e1's card counts no fog and opens no map", () => {
			expect([layout.cards.e1.fog, layout.cards.e1.drills]).toEqual([0, false]);
		});
	});

	describe('When the layout is computed with dismissed fog', () => {
		const layout = layoutMap(map, { showDismissed: true });

		it('Then f2 and f4 show too, marked dismissed', () => {
			expect(
				layout.lanes[0].fog.map((f) => [f.item.id, f.dismissed, f.item.reason]).sort()
			).toEqual([
				['f1', false, null],
				['f2', true, 'answered'],
				['f4', true, 'stale']
			]);
		});

		it("Then e1's card still counts open fog only", () => {
			expect(layout.cards.e1.fog).toBe(0);
		});
	});
});

describe('Given a workspace map with two sessions', () => {
	const map: MapResult = {
		scope: 'workspace',
		entry: null,
		sessions: [
			{ session: 's1', entries: [node('e1')], fog: [] },
			{ session: 's2', entries: [node('e2', { session: 's2', blocked_by: ['e1'] })], fog: [] },
			{ session: 's3', entries: [], fog: [] }
		]
	};

	describe('When the layout is computed', () => {
		const layout = layoutMap(map);

		it('Then each session with something to show has its own lane', () => {
			expect(layout.lanes.map((l) => l.session)).toEqual(['s1', 's2']);
		});

		it('Then depth counts blockers in other lanes', () => {
			expect(layout.cards.e2.column).toBe(1);
		});

		it('Then the second lane starts below the first', () => {
			const [first, second] = layout.lanes;

			expect(second.y).toBe(first.y + first.height + geometry.laneGap);
		});
	});
});

describe("Given an entry's own map", () => {
	const map: MapResult = {
		scope: 'entry',
		entry: node('e4', {
			children: [node('e5'), node('e6', { blocked_by: ['e5'] })],
			fog: [fog('f2')]
		}),
		sessions: []
	};

	describe('When the layout is computed', () => {
		const layout = layoutMap(map);

		it('Then its children are the cards, and its fog ends the lane', () => {
			expect({
				cards: layout.lanes[0].cards.map((c) => c.id),
				fog: layout.lanes[0].fog.map((f) => [f.item.id, f.beside])
			}).toEqual({ cards: ['e5', 'e6'], fog: [['f2', null]] });
		});
	});
});

describe('Given a column with a done, a waiting-on-you, and an in-progress card', () => {
	const map = sessionMap([
		node('e1', { status_group: 'done' }),
		node('e2', { status_group: 'in_progress' }),
		node('e3', { status_group: 'waiting', needs_human: true })
	]);

	describe('When the layout is computed', () => {
		const layout = layoutMap(map);

		it('Then cards needing you come first and done ones last, collapsed', () => {
			expect(layout.lanes[0].cards.map((c) => [c.id, c.height])).toEqual([
				['e3', geometry.cardHeight],
				['e2', geometry.cardHeight],
				['e1', geometry.doneHeight]
			]);
		});
	});
});

describe('Given filters', () => {
	describe('When the map checks whether they narrow the entries', () => {
		it.each([
			[{}, false],
			[{ all: true }, false],
			[{ deleted: true }, false],
			[{ needs_human: false }, false],
			[{ text: 'deploy' }, true],
			[{ session: 's1', all: true }, true]
		])('Then %o narrows: %s', (filter, expected) => {
			expect(narrows(filter)).toBe(expected);
		});
	});
});

describe('Given a map with dismissed fog on its lane and on a card', () => {
	const map = sessionMap(
		[node('e1', { fog: [fog('f2', { entry: 'e1', resolution: 'dismissed' })] })],
		[fog('f1', { resolution: 'dismissed' }), fog('f3')]
	);

	describe('When its dismissed fog is counted', () => {
		it('Then both count', () => {
			expect(dismissedFog(map)).toBe(2);
		});
	});
});
