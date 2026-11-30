import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { restoreScrolls, saveScrolls } from './scrolls';

/** A screen with a list box scrolled 320 pixels down; jsdom lays nothing out, so sizes are set. */
function screenWithList(scrollTop: number) {
	document.body.innerHTML =
		'<div data-screen><header></header><div class="list"><ol></ol></div></div>';
	const list = document.querySelector<HTMLElement>('.list')!;
	Object.defineProperty(list, 'scrollHeight', { configurable: true, value: 2000 });
	Object.defineProperty(list, 'clientHeight', { configurable: true, value: 600 });
	list.scrollTop = scrollTop;
	return list;
}

afterEach(() => {
	document.body.innerHTML = '';
});

describe('Given the list scrolled 320 pixels down, left, and drawn again on Back', () => {
	let list: HTMLElement;

	beforeEach(async () => {
		const saved = saveScrolls(screenWithList(320).closest('[data-screen]')!);
		list = screenWithList(0);
		await restoreScrolls(() => document.querySelector('[data-screen]'), saved);
	});

	it('Then the list is scrolled 320 pixels down again', () => {
		expect(list.scrollTop).toBe(320);
	});
});
