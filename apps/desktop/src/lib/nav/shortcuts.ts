import { currentPlatform, usesCtrl } from '$lib/platform';
import type { Platform } from '$lib/api/types';

/**
 * The app-wide shortcuts. On macOS: Cmd+L, Cmd+Shift+C, Cmd+R, and Cmd+[ and
 * Cmd+] for back and forward; the app menu takes Settings and Quit. On
 * Linux, which has no app menu, Ctrl takes Cmd's place, Ctrl+, opens
 * Settings, Ctrl+W closes the window, Ctrl+Q quits, and Alt+Left and
 * Alt+Right go back and forward too (release-arch-linux FR-008). Windows
 * takes Linux's, and F5 refreshes too, as Windows apps do (windows-release
 * FR-008), as does every other key WebView2 would reload the page on.
 */
export type Shortcut =
	'open-reference' | 'copy-link' | 'refresh' | 'back' | 'forward' | 'settings' | 'close' | 'quit';

type Press = Pick<KeyboardEvent, 'key' | 'metaKey' | 'ctrlKey' | 'altKey' | 'shiftKey'>;

/** Names the app shortcut a key press is on `platform`, or null for any other key. */
export function shortcutFor(event: Press, platform: Platform = currentPlatform()): Shortcut | null {
	if (platform === 'windows' && reloadsWebView2(event)) return 'refresh';
	return usesCtrl(platform) ? ctrlShortcut(event) : macShortcut(event);
}

/**
 * Whether WebView2 would reload the page: F5, with Ctrl or Shift or neither,
 * and Ctrl+R, with Shift or without. The webview never reloads (FR-027).
 */
function reloadsWebView2(event: Press): boolean {
	if (event.metaKey || event.altKey) return false;
	return event.key === 'F5' || (event.ctrlKey && event.key.toLowerCase() === 'r');
}

function macShortcut(event: Press): Shortcut | null {
	if (!event.metaKey || event.ctrlKey || event.altKey) return null;
	return commandKey(event);
}

function ctrlShortcut(event: Press): Shortcut | null {
	if (event.altKey && !event.ctrlKey && !event.metaKey && !event.shiftKey) {
		if (event.key === 'ArrowLeft') return 'back';
		if (event.key === 'ArrowRight') return 'forward';
		return null;
	}
	if (!event.ctrlKey || event.metaKey || event.altKey) return null;
	const key = event.key.toLowerCase();
	if (key === ',' && !event.shiftKey) return 'settings';
	if (key === 'w' && !event.shiftKey) return 'close';
	if (key === 'q' && !event.shiftKey) return 'quit';
	return commandKey(event);
}

/** The shortcut a key is with the platform's command modifier held. */
function commandKey(event: Press): Shortcut | null {
	const key = event.key.toLowerCase();
	if (key === 'l' && !event.shiftKey) return 'open-reference';
	if (key === 'c' && event.shiftKey) return 'copy-link';
	// The command key with R refreshes the data; the webview never reloads (FR-027).
	if (key === 'r' && !event.shiftKey) return 'refresh';
	if (key === '[' && !event.shiftKey) return 'back';
	if (key === ']' && !event.shiftKey) return 'forward';
	return null;
}
