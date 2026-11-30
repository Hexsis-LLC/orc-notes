import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { blockLinkMenu } from './links';

function rightClick(target: Element): MouseEvent {
	const event = new MouseEvent('contextmenu', { bubbles: true, cancelable: true });
	target.dispatchEvent(event);
	return event;
}

beforeEach(() => {
	document.body.innerHTML = `<p>A note with <a href="https://example.com/docs"><em>the docs</em></a>.</p>`;
	document.addEventListener('contextmenu', blockLinkMenu);
});

afterEach(() => {
	document.removeEventListener('contextmenu', blockLinkMenu);
	document.body.innerHTML = '';
});

describe('Given a link in a note', () => {
	it("When it's right-clicked, even on its text, then WebKit's menu with Open Link doesn't show", () => {
		expect(rightClick(document.querySelector('em')!).defaultPrevented).toBe(true);
	});

	it("When the note's other text is right-clicked, then the menu shows as usual", () => {
		expect(rightClick(document.querySelector('p')!).defaultPrevented).toBe(false);
	});
});
