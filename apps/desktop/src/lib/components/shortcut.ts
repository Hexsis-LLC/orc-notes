// Keyboard shortcuts as macOS shows them in menus and Spotlight.

export type Modifier = 'ctrl' | 'alt' | 'shift' | 'cmd';

/** macOS's modifier order: Control, Option, Shift, Command. */
const order: Modifier[] = ['ctrl', 'alt', 'shift', 'cmd'];

const glyphs: Record<Modifier, string> = { ctrl: '⌃', alt: '⌥', shift: '⇧', cmd: '⌘' };
const names: Record<Modifier, string> = {
	ctrl: 'Control',
	alt: 'Option',
	shift: 'Shift',
	cmd: 'Command'
};

const aliases: Record<string, Modifier> = {
	ctrl: 'ctrl',
	control: 'ctrl',
	alt: 'alt',
	option: 'alt',
	shift: 'shift',
	cmd: 'cmd',
	command: 'cmd',
	meta: 'cmd'
};

/** A shortcut such as "Cmd+Shift+C", as its glyphs in macOS's order, the key last and uppercase. */
export function shortcutGlyphs(keys: string): string[] {
	const parts = keys.split('+').map((part) => part.trim());
	const key = parts.pop() ?? '';
	const held = new Set(parts.map((part) => aliases[part.toLowerCase()]).filter(Boolean));
	return [
		...order.filter((modifier) => held.has(modifier)).map((m) => glyphs[m]),
		key.toUpperCase()
	];
}

/** The shortcut as one string, for a tooltip: "⇧⌘C". */
export function shortcutText(keys: string): string {
	return shortcutGlyphs(keys).join('');
}

/** The shortcut spoken: "Shift Command C". */
export function shortcutName(keys: string): string {
	const parts = keys.split('+').map((part) => part.trim());
	const key = parts.pop() ?? '';
	const held = new Set(parts.map((part) => aliases[part.toLowerCase()]).filter(Boolean));
	return [...order.filter((m) => held.has(m)).map((m) => names[m]), key.toUpperCase()].join(' ');
}
