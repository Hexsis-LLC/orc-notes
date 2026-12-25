// Keyboard shortcuts as each platform shows them: on macOS as its menus and
// Spotlight do, as glyphs; on Linux and Windows as text, Ctrl in
// Command's place (release-arch-linux FR-008, windows-release FR-008). A shortcut is written as on macOS, such as
// "Cmd+Shift+C".
import { currentPlatform, usesCtrl } from '$lib/platform';
import type { Platform } from '$lib/api/types';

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

/** Linux's and Windows' modifier order: Ctrl, Alt, Shift. Command is Ctrl there. */
const ctrlOrder: Modifier[] = ['ctrl', 'alt', 'shift'];
const ctrlText: Record<Modifier, string> = {
	ctrl: 'Ctrl',
	alt: 'Alt',
	shift: 'Shift',
	cmd: 'Ctrl'
};
const ctrlNames: Record<Modifier, string> = {
	ctrl: 'Control',
	alt: 'Alt',
	shift: 'Shift',
	cmd: 'Control'
};

/** The modifiers held and the key, uppercase. Command counts as Ctrl off macOS. */
function parse(keys: string, platform: Platform): { held: Set<Modifier>; key: string } {
	const parts = keys.split('+').map((part) => part.trim());
	const key = (parts.pop() ?? '').toUpperCase();
	const held = new Set(parts.map((part) => aliases[part.toLowerCase()]).filter(Boolean));
	if (usesCtrl(platform) && held.delete('cmd')) held.add('ctrl');
	return { held, key };
}

/**
 * A shortcut such as "Cmd+Shift+C", as its parts in the platform's order,
 * the key last and uppercase: macOS's glyphs, or Linux's and Windows' words.
 */
export function shortcutGlyphs(keys: string, platform: Platform = currentPlatform()): string[] {
	const { held, key } = parse(keys, platform);
	if (usesCtrl(platform)) {
		return [...ctrlOrder.filter((m) => held.has(m)).map((m) => ctrlText[m]), key];
	}
	return [...order.filter((m) => held.has(m)).map((m) => glyphs[m]), key];
}

/** The shortcut as one string, for a tooltip: "⇧⌘C" on macOS, "Ctrl+Shift+C" elsewhere. */
export function shortcutText(keys: string, platform: Platform = currentPlatform()): string {
	return shortcutGlyphs(keys, platform).join(usesCtrl(platform) ? '+' : '');
}

/** The shortcut spoken: "Shift Command C" on macOS, "Control Shift C" elsewhere. */
export function shortcutName(keys: string, platform: Platform = currentPlatform()): string {
	const { held, key } = parse(keys, platform);
	const [modifiers, spoken] = usesCtrl(platform) ? [ctrlOrder, ctrlNames] : [order, names];
	return [...modifiers.filter((m) => held.has(m)).map((m) => spoken[m]), key].join(' ');
}
