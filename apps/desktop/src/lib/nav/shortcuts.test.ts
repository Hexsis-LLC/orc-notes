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

// On Linux, Ctrl takes Command's place, and Alt with the arrows goes back
// and forward, with no app menu to take Settings or Quit
// (release-arch-linux FR-008).
describe('Given the app shortcuts on Linux', () => {
	const linux = (key: string, modifiers: Partial<KeyboardEvent> = {}) =>
		shortcutFor(press(key, modifiers), 'linux');

	it('When Ctrl+L is pressed, then it opens Open reference', () => {
		expect(linux('l', { ctrlKey: true })).toBe('open-reference');
	});

	it('When Ctrl+Shift+C is pressed, then it copies the current view', () => {
		expect(linux('C', { ctrlKey: true, shiftKey: true })).toBe('copy-link');
	});

	it('When Ctrl+R is pressed, then it refreshes the data', () => {
		expect(linux('r', { ctrlKey: true })).toBe('refresh');
	});

	it('When Ctrl+, is pressed, then it opens Settings', () => {
		expect(linux(',', { ctrlKey: true })).toBe('settings');
	});

	it('When Ctrl+Q is pressed, then it quits', () => {
		expect(linux('q', { ctrlKey: true })).toBe('quit');
	});

	it('When Ctrl+W is pressed, then it closes the window', () => {
		expect(linux('w', { ctrlKey: true })).toBe('close');
	});

	it('When Alt+Left is pressed, then it goes back', () => {
		expect(linux('ArrowLeft', { altKey: true })).toBe('back');
	});

	it('When Alt+Right is pressed, then it goes forward', () => {
		expect(linux('ArrowRight', { altKey: true })).toBe('forward');
	});

	it('When Ctrl+[ is pressed, then it goes back', () => {
		expect(linux('[', { ctrlKey: true })).toBe('back');
	});

	it('When Ctrl+] is pressed, then it goes forward', () => {
		expect(linux(']', { ctrlKey: true })).toBe('forward');
	});

	it('When Ctrl+Shift+R is pressed, then it is no shortcut', () => {
		expect(linux('R', { ctrlKey: true, shiftKey: true })).toBeNull();
	});

	it('When Super+L is pressed, then it is no shortcut', () => {
		expect(linux('l', { metaKey: true })).toBeNull();
	});

	it('When Ctrl+C is pressed, then it is left to the system copy', () => {
		expect(linux('c', { ctrlKey: true })).toBeNull();
	});
});

// Windows takes Linux's shortcuts, and F5 refreshes too (windows-release
// FR-008).
describe('Given the app shortcuts on Windows', () => {
	const windows = (key: string, modifiers: Partial<KeyboardEvent> = {}) =>
		shortcutFor(press(key, modifiers), 'windows');

	it.each([
		['Ctrl+L', 'l', 'open-reference'],
		['Ctrl+R', 'r', 'refresh'],
		['Ctrl+,', ',', 'settings'],
		['Ctrl+W', 'w', 'close'],
		['Ctrl+Q', 'q', 'quit']
	])('When %s is pressed, then it is the shortcut it is on Linux', (_, key, shortcut) => {
		expect(windows(key, { ctrlKey: true })).toBe(shortcut);
	});

	it('When Alt+Left is pressed, then it goes back', () => {
		expect(windows('ArrowLeft', { altKey: true })).toBe('back');
	});

	it('When F5 is pressed, then it refreshes the data', () => {
		expect(windows('F5')).toBe('refresh');
	});

	// WebView2 reloads the page on these too, past its cache (FR-027).
	it.each([
		['Ctrl+F5', 'F5', { ctrlKey: true }],
		['Shift+F5', 'F5', { shiftKey: true }],
		['Ctrl+Shift+R', 'R', { ctrlKey: true, shiftKey: true }]
	])('When %s is pressed, then it refreshes the data', (_, key, modifiers) => {
		expect(windows(key, modifiers)).toBe('refresh');
	});

	it('When the Windows key and L are pressed, then it is no shortcut', () => {
		expect(windows('l', { metaKey: true })).toBeNull();
	});
});

describe('Given the app shortcuts on macOS', () => {
	it('When F5 is pressed, then it is no shortcut', () => {
		expect(shortcutFor(press('F5'), 'macos')).toBeNull();
	});

	it('When Ctrl+L is pressed, then it is no shortcut', () => {
		expect(shortcutFor(press('l', { ctrlKey: true }), 'macos')).toBeNull();
	});

	it('When Cmd+, is pressed, then it is left to the app menu', () => {
		expect(shortcutFor(press(',', { metaKey: true }), 'macos')).toBeNull();
	});

	it('When Cmd+W is pressed, then it is left to the app menu', () => {
		expect(shortcutFor(press('w', { metaKey: true }), 'macos')).toBeNull();
	});
});
