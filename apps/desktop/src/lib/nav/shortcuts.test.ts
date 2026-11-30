import { describe, expect, it } from 'vitest';
import { shortcutFor } from './shortcuts';

const press = (key: string, modifiers: Partial<KeyboardEvent> = {}) => ({
	key,
	metaKey: false,
	ctrlKey: false,
	altKey: false,
	shiftKey: false,
	...modifiers
});

describe('Given the app shortcuts', () => {
	it('When Cmd+L is pressed, then it opens Open reference', () => {
		expect(shortcutFor(press('l', { metaKey: true }))).toBe('open-reference');
	});

	it('When Cmd+Shift+C is pressed, then it copies the current view', () => {
		expect(shortcutFor(press('C', { metaKey: true, shiftKey: true }))).toBe('copy-link');
	});

	it('When Cmd+R is pressed, then it refreshes the data', () => {
		expect(shortcutFor(press('r', { metaKey: true }))).toBe('refresh');
	});

	it('When Cmd+[ is pressed, then it goes back', () => {
		expect(shortcutFor(press('[', { metaKey: true }))).toBe('back');
	});

	it('When Cmd+] is pressed, then it goes forward', () => {
		expect(shortcutFor(press(']', { metaKey: true }))).toBe('forward');
	});

	it('When Cmd+C is pressed, then it is left to the system copy', () => {
		expect(shortcutFor(press('c', { metaKey: true }))).toBeNull();
	});

	it('When L is pressed without Cmd, then it is no shortcut', () => {
		expect(shortcutFor(press('l'))).toBeNull();
	});
});
