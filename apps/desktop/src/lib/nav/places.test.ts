import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { HIGHLIGHT_FOR, Trail, findPlace, highlight, opener, placeKey } from './places';

describe('Given Waiting on you, then e12 opened over its place on the map', () => {
	let trail: Trail;

	beforeEach(() => {
		trail = new Trail();
		trail.left('/waiting', placeKey('orc-notes', 'e12'), 'e12, Pick a design');
		trail.left('/w/orc-notes/map?focus=e12', placeKey('orc-notes', 'e12'), 'e12, Pick a design');
	});

	describe('When Back arrives at the map', () => {
		it("Then it returns to e12's place there", () => {
			expect(trail.returnTo('/w/orc-notes/map?focus=e12')).toEqual({
				key: 'orc-notes/e12',
				label: 'e12, Pick a design'
			});
		});
	});

	describe('When Back arrives at the map and then at Waiting on you', () => {
		it("Then each returns to e12's place", () => {
			const places = [trail.returnTo('/w/orc-notes/map?focus=e12'), trail.returnTo('/waiting')].map(
				(p) => p?.key
			);

			expect(places).toEqual(['orc-notes/e12', 'orc-notes/e12']);
		});
	});

	describe('When going back two pages at once arrives at Waiting on you', () => {
		it('Then it returns to e12 and spends the map step too', () => {
			const back = trail.returnTo('/waiting');

			expect([back?.key, trail.peek()]).toEqual(['orc-notes/e12', null]);
		});
	});

	describe('When a page nothing was opened from is reached', () => {
		it('Then there is no place to return to', () => {
			expect(trail.returnTo('/w/orc-notes/list')).toBeNull();
		});
	});
});

describe('Given a place', () => {
	let place: HTMLElement;

	beforeEach(() => {
		vi.useFakeTimers();
		place = document.body.appendChild(document.createElement('li'));
		highlight(place);
	});

	afterEach(() => {
		place.remove();
		vi.useRealTimers();
	});

	describe('When it is highlighted', () => {
		it('Then it is marked as the place you came back to', () => {
			expect(place.hasAttribute('data-returned')).toBe(true);
		});
	});

	describe('When the highlight has shown for 1.5 seconds', () => {
		beforeEach(() => vi.advanceTimersByTime(HIGHLIGHT_FOR));

		it('Then it is gone', () => {
			expect(place.hasAttribute('data-returned')).toBe(false);
		});
	});
});

describe('Given a map card with its detail link before its title link', () => {
	it('When its opener is found, then it is the title link marked data-opener', () => {
		const card = document.createElement('div');
		card.innerHTML = '<a href="/detail">Detail</a><a href="/map" data-opener>Title</a>';

		expect(opener(card).getAttribute('href')).toBe('/map');
	});
});

describe("Given a frozen copy of the map holding e30's card, over a screen still loading", () => {
	beforeEach(() => {
		document.body.innerHTML = `
			<div data-screen><p>Loading</p></div>
			<div aria-hidden="true"><div data-place="orc-notes/e30"></div></div>`;
	});

	afterEach(() => {
		document.body.innerHTML = '';
	});

	it("When e30's place is looked for, then it is not found in the copy", () => {
		expect(findPlace('orc-notes/e30')).toBeNull();
	});
});
