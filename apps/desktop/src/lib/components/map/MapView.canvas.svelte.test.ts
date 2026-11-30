// The map as a canvas (FR-032): AC-045's gestures, keys, and zoom control,
// and AC-046's opening, remembering, focus, and reduced motion.
import { fireEvent, render, screen } from '@testing-library/svelte';
import { flushSync } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { arrival } from '$lib/nav/arrival';
import { chainSession } from '$lib/testing/map';
import { fit, nextStep, type Camera } from './camera';
import { layoutMap } from './layout';
import MapView from './MapView.svelte';

const layout = layoutMap(chainSession);
/** The canvas jsdom pretends to lay out, 1000 by 600. */
const view = { width: 1000, height: 600 };
/** The whole map with its padding, as MapView draws it. */
const content = { x: 0, y: 0, width: layout.width + 48, height: layout.height + 32 };
/** The whole map fitted from the top left, its padding the margin. */
const fitted = fit(content, view, 0, 1, 'start');

const canvas = () => document.querySelector<HTMLElement>('.canvas')!;
const map = () => document.querySelector<HTMLElement>('.map')!;
const card = (id: string) => document.querySelector<HTMLElement>(`[data-entry="${id}"]`)!;

/** A camera to three decimal places, as precise as a transform reads back. */
const near = (c: Camera): Camera => ({
	x: Number(c.x.toFixed(3)),
	y: Number(c.y.toFixed(3)),
	zoom: Number(c.zoom.toFixed(3))
});

/**
 * The camera the map is drawn with, read back from its transform, which
 * jsdom writes as `translate(Xpx)` when Y is 0.
 */
function camera(): Camera {
	const found = /translate\((\S+?)px(?:, (\S+?)px)?\) scale\((\S+)\)/.exec(map().style.transform);
	if (!found) throw new Error(`no camera in "${map().style.transform}"`);
	return near({ x: Number(found[1]), y: Number(found[2] ?? 0), zoom: Number(found[3]) });
}

/** Where a map point is drawn on the canvas. */
const onScreen = (c: Camera, mx: number, my: number) => [c.x + mx * c.zoom, c.y + my * c.zoom];

/** jsdom lays nothing out; give the map's frame the canvas's size. */
function layOut() {
	for (const [name, size] of [
		['clientWidth', view.width],
		['clientHeight', view.height]
	] as const) {
		Object.defineProperty(HTMLElement.prototype, name, {
			configurable: true,
			get(this: HTMLElement) {
				return this.classList.contains('frame') ? size : 0;
			}
		});
	}
}

function forgetLayOut() {
	Reflect.deleteProperty(HTMLElement.prototype, 'clientWidth');
	Reflect.deleteProperty(HTMLElement.prototype, 'clientHeight');
}

function show(props: { focus?: string; view?: string } = {}) {
	const shown = render(MapView, {
		props: { layout, workspace: 'ws', label: 'Session map: s1', view: 'ws/session/s1', ...props }
	});
	flushSync();
	return shown;
}

function gesture(type: string, init: { scale: number; clientX: number; clientY: number }) {
	const event = Object.assign(new Event(type, { bubbles: true, cancelable: true }), init);
	canvas().dispatchEvent(event);
	flushSync();
	return event;
}

function reduceMotion(reduce: boolean) {
	window.matchMedia = ((query: string) => ({
		matches: reduce && query.includes('reduce'),
		media: query
	})) as unknown as typeof window.matchMedia;
}

beforeEach(() => {
	localStorage.clear();
	layOut();
});

afterEach(() => {
	forgetLayOut();
	vi.useRealTimers();
	Reflect.deleteProperty(window, 'matchMedia');
});

describe('Given AC-045: a map on a 1000 by 600 canvas', () => {
	let before: Camera;

	beforeEach(() => {
		show();
		before = camera();
	});

	describe('When a wheel event without a modifier scrolls by (30, 50)', () => {
		let allowed: boolean;

		beforeEach(async () => {
			allowed = await fireEvent.wheel(canvas(), { deltaX: 30, deltaY: 50 });
			flushSync();
		});

		it('Then the map pans by (-30, -50)', () => {
			expect(camera()).toEqual(near({ ...before, x: before.x - 30, y: before.y - 50 }));
		});

		it("Then the page doesn't scroll", () => {
			expect(allowed).toBe(false);
		});
	});

	describe('When a wheel event with Ctrl zooms in at (300, 200)', () => {
		beforeEach(async () => {
			await fireEvent.wheel(canvas(), { deltaY: -20, ctrlKey: true, clientX: 300, clientY: 200 });
			flushSync();
		});

		it('Then the map point under the pointer stays under it as the zoom grows', () => {
			const point = [(300 - before.x) / before.zoom, (200 - before.y) / before.zoom] as const;
			const after = camera();

			expect([after.zoom > before.zoom, onScreen(after, ...point).map(Math.round)]).toEqual([
				true,
				[300, 200]
			]);
		});
	});

	describe('When a wheel event with Cmd zooms out', () => {
		beforeEach(async () => {
			await fireEvent.wheel(canvas(), { deltaY: 20, metaKey: true, clientX: 300, clientY: 200 });
			flushSync();
		});

		it('Then the zoom shrinks', () => {
			expect(camera().zoom).toBeLessThan(before.zoom);
		});
	});

	describe('When a WebKit pinch spreads to 1.2× at (500, 300)', () => {
		let change: Event;

		beforeEach(() => {
			gesture('gesturestart', { scale: 1, clientX: 500, clientY: 300 });
			change = gesture('gesturechange', { scale: 1.2, clientX: 500, clientY: 300 });
		});

		it('Then the map zooms by 1.2× about the pointer', () => {
			expect(camera().zoom).toBeCloseTo(before.zoom * 1.2);
		});

		it("Then WebKit doesn't zoom the page", () => {
			expect(change.defaultPrevented).toBe(true);
		});
	});

	describe('When empty canvas is dragged by (60, 30)', () => {
		beforeEach(async () => {
			await fireEvent.pointerDown(canvas(), {
				button: 0,
				pointerId: 1,
				clientX: 100,
				clientY: 100
			});
			await fireEvent.pointerMove(canvas(), { pointerId: 1, clientX: 160, clientY: 130 });
			await fireEvent.pointerUp(canvas(), { pointerId: 1, clientX: 160, clientY: 130 });
			flushSync();
		});

		it('Then the map pans by (60, 30)', () => {
			expect(camera()).toEqual(near({ ...before, x: before.x + 60, y: before.y + 30 }));
		});
	});

	describe('When a drag starts on a card', () => {
		beforeEach(async () => {
			await fireEvent.pointerDown(card('e2'), {
				button: 0,
				pointerId: 1,
				clientX: 100,
				clientY: 100
			});
			await fireEvent.pointerMove(canvas(), { pointerId: 1, clientX: 160, clientY: 130 });
			flushSync();
		});

		it("Then the map doesn't move", () => {
			expect(camera()).toEqual(before);
		});
	});

	describe('When a drag starts on a card with Space held', () => {
		beforeEach(async () => {
			await fireEvent.keyDown(document.body, { key: ' ', code: 'Space' });
			await fireEvent.pointerDown(card('e2'), {
				button: 0,
				pointerId: 1,
				clientX: 100,
				clientY: 100
			});
			await fireEvent.pointerMove(canvas(), { pointerId: 1, clientX: 160, clientY: 130 });
			flushSync();
		});

		it('Then the map pans', () => {
			expect(camera()).toEqual(near({ ...before, x: before.x + 60, y: before.y + 30 }));
		});
	});

	describe('When the canvas has focus and the right arrow is pressed', () => {
		beforeEach(async () => {
			canvas().focus();
			await fireEvent.keyDown(canvas(), { key: 'ArrowRight' });
			flushSync();
		});

		it('Then the map pans to show what is right of it', () => {
			expect(camera()).toEqual(near({ ...before, x: before.x - 64 }));
		});
	});

	describe('When a card has focus and the right arrow is pressed', () => {
		beforeEach(async () => {
			const link = card('e1').querySelector('a')!;
			await fireEvent.keyDown(link, { key: 'ArrowRight' });
			flushSync();
		});

		it("Then the map doesn't pan", () => {
			expect(camera().x).toBe(before.x);
		});
	});

	describe('When Cmd + is pressed', () => {
		beforeEach(async () => {
			await fireEvent.keyDown(document.body, { key: '=', metaKey: true });
			flushSync();
		});

		it('Then the map zooms in to the next step', () => {
			expect(camera().zoom).toBe(nextStep(before.zoom, 1));
		});
	});

	describe('When Cmd − is pressed', () => {
		beforeEach(async () => {
			await fireEvent.keyDown(document.body, { key: '-', metaKey: true });
			flushSync();
		});

		it('Then the map zooms out to the next step', () => {
			expect(camera().zoom).toBe(nextStep(before.zoom, -1));
		});
	});

	describe('When Cmd 0 is pressed', () => {
		beforeEach(async () => {
			await fireEvent.keyDown(document.body, { key: '0', metaKey: true });
			flushSync();
		});

		it('Then the map shows at 100%', () => {
			expect(camera().zoom).toBe(1);
		});
	});

	describe('When the map is zoomed to 100% and Shift 1 is pressed', () => {
		beforeEach(async () => {
			await fireEvent.keyDown(document.body, { key: '0', metaKey: true });
			await fireEvent.keyDown(document.body, { key: '!', code: 'Digit1', shiftKey: true });
			flushSync();
		});

		it('Then the whole map is fitted again', () => {
			expect(camera()).toEqual(near(fitted));
		});
	});

	describe('When Shift 1 is typed in a text field', () => {
		beforeEach(async () => {
			await fireEvent.keyDown(document.body, { key: '0', metaKey: true });
			const field = document.body.appendChild(document.createElement('input'));
			await fireEvent.keyDown(field, { key: '!', code: 'Digit1', shiftKey: true });
			field.remove();
			flushSync();
		});

		it('Then the zoom stays at 100%', () => {
			expect(camera().zoom).toBe(1);
		});
	});

	describe('When the map is fitted', () => {
		it('Then the zoom control shows its zoom as a percentage', () => {
			expect(screen.getByRole('status', { name: 'Zoom level' }).textContent).toBe(
				`${Math.round(fitted.zoom * 100)}%`
			);
		});
	});

	describe("When the zoom control's Zoom in is clicked", () => {
		beforeEach(async () => {
			await fireEvent.click(screen.getByRole('button', { name: 'Zoom in' }));
			flushSync();
		});

		it('Then the map zooms in to the next step', () => {
			expect(camera().zoom).toBe(nextStep(before.zoom, 1));
		});
	});

	describe("When the zoom control's Zoom out is clicked", () => {
		beforeEach(async () => {
			await fireEvent.click(screen.getByRole('button', { name: 'Zoom out' }));
			flushSync();
		});

		it('Then the map zooms out to the next step', () => {
			expect(camera().zoom).toBe(nextStep(before.zoom, -1));
		});
	});

	describe("When the zoom control's 100% and then Fit are clicked", () => {
		let at100: number;

		beforeEach(async () => {
			await fireEvent.click(screen.getByRole('button', { name: 'Zoom to 100%' }));
			flushSync();
			at100 = camera().zoom;
			await fireEvent.click(screen.getByRole('button', { name: 'Fit the map' }));
			flushSync();
		});

		it('Then the map goes to 100% and then back to fitted', () => {
			expect([at100, camera()]).toEqual([1, near(fitted)]);
		});
	});
});

describe('Given AC-046: a map opened for the first time', () => {
	beforeEach(() => {
		show();
	});

	it("Then it's fitted to its cards", () => {
		expect(camera()).toEqual(near(fitted));
	});
});

describe('Given AC-046: a map panned and zoomed, then opened again', () => {
	let left: Camera;

	beforeEach(async () => {
		vi.useFakeTimers();
		const first = show();
		await fireEvent.wheel(canvas(), { deltaX: 120, deltaY: 40 });
		await fireEvent.wheel(canvas(), { deltaY: -30, ctrlKey: true, clientX: 200, clientY: 100 });
		flushSync();
		left = camera();
		vi.advanceTimersByTime(1000);
		first.unmount();
		show();
	});

	it('Then it shows the same view', () => {
		expect(camera()).toEqual(left);
	});
});

/** Where a card's centre is drawn on the canvas, to the nearest pixel. */
function centreOf(id: string) {
	const c = layout.cards[id];
	return onScreen(camera(), c.x + 24 + c.width / 2, c.y + 16 + c.height / 2).map(Math.round);
}

describe('Given AC-046: a map opened with ?focus=e3', () => {
	let shown: ReturnType<typeof show>;

	beforeEach(() => {
		shown = show({ focus: 'e3' });
	});

	it("Then e3's card is centred", () => {
		expect(centreOf('e3')).toEqual([500, 300]);
	});

	describe('When a link to the same map with ?focus=e1 is followed', () => {
		beforeEach(async () => {
			await shown.rerender({ focus: 'e1' });
			flushSync();
		});

		it("Then e1's card is centred", () => {
			expect(centreOf('e1')).toEqual([500, 300]);
		});
	});
});

describe('Given AC-046: a map panned so every card is off screen', () => {
	beforeEach(() => {
		localStorage.setItem(
			'orcnotes.camera.ws/session/s1',
			JSON.stringify({ x: -9000, y: 0, zoom: 1 })
		);
		show();
	});

	describe("When e3's card takes focus", () => {
		beforeEach(async () => {
			await fireEvent.focusIn(card('e3').querySelector('a')!);
			flushSync();
		});

		it('Then it comes into view', () => {
			const e3 = layout.cards.e3;
			const [left, top] = onScreen(camera(), e3.x + 24, e3.y + 16);

			expect([
				left >= 0,
				left + e3.width <= view.width,
				top >= 0,
				top + e3.height <= view.height
			]).toEqual([true, true, true, true]);
		});
	});
});

describe('Given AC-046: reduced motion', () => {
	beforeEach(async () => {
		reduceMotion(true);
		show();
		await fireEvent.click(screen.getByRole('button', { name: 'Zoom in' }));
		flushSync();
	});

	it('Then a zoom change has no transition', () => {
		expect(map().classList.contains('easing')).toBe(false);
	});
});

describe('Given motion that is not reduced', () => {
	beforeEach(async () => {
		reduceMotion(false);
		show();
		await fireEvent.click(screen.getByRole('button', { name: 'Zoom in' }));
		flushSync();
	});

	it('Then a zoom change from the control eases', () => {
		expect(map().classList.contains('easing')).toBe(true);
	});
});

describe('Given FR-039: the canvas reached with Shift-Tab', () => {
	beforeEach(async () => {
		show();
		await fireEvent.keyDown(document.body, { key: 'Tab', shiftKey: true });
		canvas().focus();
		flushSync();
	});

	it('Then its focus ring shows', () => {
		expect(canvas().classList.contains('ring')).toBe(true);
	});

	describe('When the pointer presses on empty canvas', () => {
		beforeEach(async () => {
			await fireEvent.pointerDown(canvas(), { button: 0, pointerId: 1, clientX: 5, clientY: 5 });
			await fireEvent.pointerUp(canvas(), { pointerId: 1, clientX: 5, clientY: 5 });
			flushSync();
		});

		it('Then the ring goes, and the canvas keeps focus', () => {
			expect([canvas().classList.contains('ring'), document.activeElement === canvas()]).toEqual([
				false,
				true
			]);
		});
	});
});

describe('Given FR-039: the canvas focused by a click', () => {
	beforeEach(async () => {
		show();
		await fireEvent.pointerDown(canvas(), { button: 0, pointerId: 1, clientX: 5, clientY: 5 });
		flushSync();
	});

	it('Then no focus ring shows', () => {
		expect([document.activeElement === canvas(), canvas().classList.contains('ring')]).toEqual([
			true,
			false
		]);
	});
});

describe('Given FR-039: the dot grid', () => {
	const dots = () => ({
		size: canvas().style.getPropertyValue('--dot-size'),
		opacity: canvas().style.getPropertyValue('--dot-opacity')
	});

	beforeEach(() => {
		show();
	});

	describe('When the map shows at 100%', () => {
		beforeEach(async () => {
			await fireEvent.keyDown(document.body, { key: '0', metaKey: true });
			flushSync();
		});

		it('Then a dot shows every 24 pixels, fully', () => {
			expect(dots()).toEqual({ size: '24px', opacity: '1' });
		});
	});

	describe('When the map shows at 25%', () => {
		beforeEach(async () => {
			await fireEvent.keyDown(document.body, { key: '0', metaKey: true });
			for (let i = 0; i < 3; i += 1)
				await fireEvent.keyDown(document.body, { key: '-', metaKey: true });
			flushSync();
		});

		it('Then only every 4th dot shows, 24 pixels apart on screen', () => {
			expect(dots()).toEqual({ size: '24px', opacity: '1' });
		});
	});

	describe('When the map zooms out to 10%', () => {
		beforeEach(async () => {
			for (let i = 0; i < 6; i += 1)
				await fireEvent.keyDown(document.body, { key: '-', metaKey: true });
			flushSync();
		});

		it('Then the dots have faded out', () => {
			expect(dots().opacity).toBe('0');
		});
	});

	describe('When the map pans by (30, 50)', () => {
		let before: string;

		beforeEach(async () => {
			before = canvas().style.getPropertyValue('--dot-x');
			await fireEvent.wheel(canvas(), { deltaX: -30, deltaY: -50 });
			flushSync();
		});

		it('Then the dots move with it', () => {
			expect(parseFloat(canvas().style.getPropertyValue('--dot-x'))).toBeCloseTo(
				parseFloat(before) + 30
			);
		});
	});
});

describe('Given FR-039: the map key on a fresh machine', () => {
	const toggle = () => screen.getByRole('button', { name: 'Key' });
	const keyShown = () => document.querySelector('#map-key-panel') !== null;

	beforeEach(() => {
		show();
	});

	it('Then the key is closed', () => {
		expect([keyShown(), toggle().getAttribute('aria-expanded')]).toEqual([false, 'false']);
	});

	describe('When Key is pressed', () => {
		beforeEach(async () => {
			await fireEvent.click(toggle());
			flushSync();
		});

		it('Then the key opens, and stays open on this machine', () => {
			expect([keyShown(), localStorage.getItem('orcnotes.showMapKey')]).toEqual([true, 'true']);
		});
	});

	describe('When Key is pressed and then Esc', () => {
		beforeEach(async () => {
			await fireEvent.click(toggle());
			flushSync();
			await fireEvent.keyDown(window, { key: 'Escape' });
			flushSync();
		});

		it('Then the key closes', () => {
			expect(keyShown()).toBe(false);
		});
	});

	describe('When Key is pressed and then the canvas is clicked', () => {
		beforeEach(async () => {
			await fireEvent.click(toggle());
			flushSync();
			await fireEvent.pointerDown(canvas(), { button: 0, pointerId: 1, clientX: 5, clientY: 5 });
			flushSync();
		});

		it('Then the key closes', () => {
			expect(keyShown()).toBe(false);
		});
	});
});

describe('Given FR-038: a map left panned and zoomed, reached again by Back with ?focus=e3', () => {
	beforeEach(() => {
		localStorage.setItem(
			'orcnotes.camera.ws/session/s1',
			JSON.stringify({ x: -300, y: 40, zoom: 0.5 })
		);
		arrival.byHistory = true;
		show({ focus: 'e3' });
	});

	afterEach(() => {
		arrival.byHistory = false;
	});

	it('Then it shows the pan and zoom it was left at', () => {
		expect(camera()).toEqual({ x: -300, y: 40, zoom: 0.5 });
	});
});
