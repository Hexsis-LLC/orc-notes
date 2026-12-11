// The sidebar's resize handle: dragging, the keyboard, and the bounds. jsdom's
// window is 1024 px wide, so the main column's 480 px leaves the sidebar its
// full 420 px.
import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { sidebarWidth, storedSidebarWidth } from '$lib/prefs/preferences.svelte';
import SidebarResizer from './SidebarResizer.svelte';

const handle = () => screen.getByRole('separator', { name: 'Sidebar width' });
const shownWidth = () => Number(handle().getAttribute('aria-valuenow'));

/** Drags the handle `by` px sideways from where it sits, and lets go. */
async function drag(by: number, { release = true } = {}) {
	await fireEvent.pointerDown(handle(), { button: 0, pointerId: 1, clientX: 240 });
	await fireEvent.pointerMove(handle(), { pointerId: 1, clientX: 240 + by });
	if (release) await fireEvent.pointerUp(handle(), { pointerId: 1, clientX: 240 + by });
}

describe('Given the sidebar at its default 240 px', () => {
	beforeEach(() => {
		sidebarWidth.set(240);
		localStorage.clear();
		render(SidebarResizer);
	});

	it('When its handle is dragged 60 px right, then the sidebar is 300 px wide', async () => {
		await drag(60, { release: false });

		expect(shownWidth()).toBe(300);
	});

	it('When its handle is dragged 60 px right and let go, then 300 px is remembered', async () => {
		await drag(60);

		expect(storedSidebarWidth()).toBe(300);
	});

	it('When its handle is dragged 400 px right, then the sidebar stops at 420 px', async () => {
		await drag(400);

		expect(shownWidth()).toBe(420);
	});

	it('When its handle is dragged 100 px left, then the sidebar stops at 200 px', async () => {
		await drag(-100);

		expect(shownWidth()).toBe(200);
	});

	it('When Right Arrow is pressed on the handle, then the sidebar widens by 8 px', async () => {
		await fireEvent.keyDown(handle(), { key: 'ArrowRight' });

		expect(shownWidth()).toBe(248);
	});

	it('When Left Arrow is pressed on the handle, then the sidebar narrows by 8 px', async () => {
		await fireEvent.keyDown(handle(), { key: 'ArrowLeft' });

		expect(shownWidth()).toBe(232);
	});

	it('When End is pressed on the handle, then the sidebar is at its widest, 420 px', async () => {
		await fireEvent.keyDown(handle(), { key: 'End' });

		expect(shownWidth()).toBe(420);
	});

	it('When Home is pressed on the handle, then the sidebar is at its narrowest, 200 px', async () => {
		await fireEvent.keyDown(handle(), { key: 'Home' });

		expect(shownWidth()).toBe(200);
	});

	it('When a key resizes the sidebar, then the new width is remembered', async () => {
		await fireEvent.keyDown(handle(), { key: 'ArrowRight' });

		expect(storedSidebarWidth()).toBe(248);
	});

	it('When the handle is pressed, then focus stays in the field the person was in', async () => {
		const field = document.body.appendChild(document.createElement('input'));
		field.focus();

		await fireEvent.pointerDown(handle(), { button: 0, pointerId: 1, clientX: 240 });

		expect(document.activeElement).toBe(field);
	});

	it('Then the handle reads its width in pixels', () => {
		expect(handle().getAttribute('aria-valuetext')).toBe('240 pixels');
	});

	it('Then the handle is described as resetting with Enter', () => {
		const description = document.getElementById(handle().getAttribute('aria-describedby')!);

		expect(description?.textContent).toContain('Enter resets to 240 pixels');
	});

	it('Then the handle names its bounds', () => {
		expect([
			handle().getAttribute('aria-valuemin'),
			handle().getAttribute('aria-valuemax')
		]).toEqual(['200', '420']);
	});
});

describe('Given the sidebar dragged to 360 px', () => {
	beforeEach(() => {
		sidebarWidth.set(360);
		render(SidebarResizer);
	});

	it('When Enter is pressed on the handle, then the sidebar is back to 240 px', async () => {
		await fireEvent.keyDown(handle(), { key: 'Enter' });

		expect(shownWidth()).toBe(240);
	});

	it('When the handle is double-clicked, then the sidebar is back to 240 px', async () => {
		await fireEvent.dblClick(handle());

		expect(shownWidth()).toBe(240);
	});
});

describe('Given the sidebar mid-drag at 300 px', () => {
	let unmount: () => void;

	beforeEach(async () => {
		sidebarWidth.set(240);
		({ unmount } = render(SidebarResizer));
		await drag(60, { release: false });
	});

	it('When the handle goes away before the drag ends, then 300 px is remembered', () => {
		unmount();

		expect(storedSidebarWidth()).toBe(300);
	});
});

// A 760 px window leaves the sidebar 280 px beside the main column's 480.
describe('Given the sidebar chosen 420 px wide, in a 760 px window', () => {
	beforeEach(() => {
		windowWidth(760);
		sidebarWidth.set(420);
		render(SidebarResizer);
	});

	afterEach(() => windowWidth(1024));

	it('Then the handle names 280 px as its widest', () => {
		expect(handle().getAttribute('aria-valuemax')).toBe('280');
	});

	it('When Right Arrow is pressed, then 420 px is still remembered', async () => {
		await fireEvent.keyDown(handle(), { key: 'ArrowRight' });

		expect(storedSidebarWidth()).toBe(420);
	});

	it('When End is pressed, then 420 px is still remembered', async () => {
		await fireEvent.keyDown(handle(), { key: 'End' });

		expect(storedSidebarWidth()).toBe(420);
	});

	it('When the handle is dragged 1 px right, then 420 px is still remembered', async () => {
		await fireEvent.pointerDown(handle(), { button: 0, pointerId: 1, clientX: 280 });
		await fireEvent.pointerMove(handle(), { pointerId: 1, clientX: 281 });
		await fireEvent.pointerUp(handle(), { pointerId: 1, clientX: 281 });

		expect(storedSidebarWidth()).toBe(420);
	});

	it('When the handle is dragged away and back and the window widens to 1200 px, then the sidebar shows 420 px', async () => {
		await fireEvent.pointerDown(handle(), { button: 0, pointerId: 1, clientX: 280 });
		await fireEvent.pointerMove(handle(), { pointerId: 1, clientX: 220 });
		await fireEvent.pointerMove(handle(), { pointerId: 1, clientX: 280 });
		await fireEvent.pointerUp(handle(), { pointerId: 1, clientX: 280 });

		windowWidth(1200);

		await waitFor(() => expect(shownWidth()).toBe(420));
	});

	it('When Left Arrow is pressed, then the narrower 272 px is remembered', async () => {
		await fireEvent.keyDown(handle(), { key: 'ArrowLeft' });

		expect(storedSidebarWidth()).toBe(272);
	});
});

/** Resizes jsdom's window, as the person resizing the app's would. */
function windowWidth(width: number) {
	Object.defineProperty(window, 'innerWidth', { configurable: true, value: width });
	window.dispatchEvent(new Event('resize'));
}
