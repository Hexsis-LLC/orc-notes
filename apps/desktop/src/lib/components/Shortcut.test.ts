import { render } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import { shortcutName, shortcutText } from './shortcut';
import Shortcut from './Shortcut.svelte';

const keysOf = (container: HTMLElement) =>
	[...container.querySelectorAll('.shortcut .key')].map((key) => key.textContent);

describe('Given a shortcut written in any order with a lower-case key', () => {
	describe('When it renders as a hint', () => {
		it("Then each modifier and the key are their own glyph, in macOS's order, the key uppercase", () => {
			const { container } = render(Shortcut, { props: { keys: 'Cmd+Shift+Alt+Ctrl+k' } });

			expect(keysOf(container)).toEqual(['⌃', '⌥', '⇧', '⌘', 'K']);
		});

		it('Then screen readers skip it by default', () => {
			const { container } = render(Shortcut, { props: { keys: 'Cmd+L' } });

			expect(container.querySelector('kbd')!.getAttribute('aria-hidden')).toBe('true');
		});
	});

	describe('When it is shown to screen readers', () => {
		it('Then it reads as words', () => {
			const { container } = render(Shortcut, { props: { keys: 'Cmd+Shift+C', hidden: false } });

			expect(container.querySelector('kbd')!.getAttribute('aria-label')).toBe('Shift Command C');
		});
	});

	describe('When it goes in a tooltip', () => {
		it('Then it is the glyphs as one string', () => {
			expect(shortcutText('Shift+Cmd+c')).toBe('⇧⌘C');
		});
	});

	describe('When it is spoken', () => {
		it("Then modifiers come by name in macOS's order", () => {
			expect(shortcutName('Cmd+Option+r')).toBe('Option Command R');
		});
	});
});

// On Linux a shortcut reads as text, Ctrl in Command's place
// (release-arch-linux FR-008).
describe('Given a shortcut on Linux', () => {
	it('When it goes in a tooltip, then Command reads as Ctrl, joined with +', () => {
		expect(shortcutText('Cmd+Shift+c', 'linux')).toBe('Ctrl+Shift+C');
	});

	it('When it is spoken, then Command is spoken as Control', () => {
		expect(shortcutName('Cmd+Shift+c', 'linux')).toBe('Control Shift C');
	});

	it('When it renders as a hint, then it shows the text with + between the keys', () => {
		const { container } = render(Shortcut, { props: { keys: 'Cmd+L', platform: 'linux' } });

		expect(container.querySelector('kbd')!.textContent).toBe('Ctrl+L');
	});
});

// Windows shows shortcuts as Linux does (windows-release FR-008).
describe('Given a shortcut on Windows', () => {
	it('When it goes in a tooltip, then Command reads as Ctrl, joined with +', () => {
		expect(shortcutText('Cmd+Shift+c', 'windows')).toBe('Ctrl+Shift+C');
	});

	it('When it is spoken, then Command is spoken as Control', () => {
		expect(shortcutName('Cmd+Shift+c', 'windows')).toBe('Control Shift C');
	});

	it('When it renders as a hint, then it shows the text with + between the keys', () => {
		const { container } = render(Shortcut, { props: { keys: 'Cmd+L', platform: 'windows' } });

		expect(container.querySelector('kbd')!.textContent).toBe('Ctrl+L');
	});
});
