/** The app-wide shortcuts: Cmd+L, Cmd+Shift+C, and Cmd+R. */
export type Shortcut = 'open-reference' | 'copy-link' | 'refresh';

/** Names the app shortcut a key press is, or null for any other key. */
export function shortcutFor(
	event: Pick<KeyboardEvent, 'key' | 'metaKey' | 'ctrlKey' | 'altKey' | 'shiftKey'>
): Shortcut | null {
	if (!event.metaKey || event.ctrlKey || event.altKey) return null;
	const key = event.key.toLowerCase();
	if (key === 'l' && !event.shiftKey) return 'open-reference';
	if (key === 'c' && event.shiftKey) return 'copy-link';
	// Cmd+R refreshes the data; the webview never reloads (FR-027).
	if (key === 'r' && !event.shiftKey) return 'refresh';
	return null;
}
