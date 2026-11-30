// Stopping a listener fails only when the IPC behind it is already gone.
import { onMenu, type MenuItem } from '$lib/api';

/** What each app menu item does in the front end. */
export type MenuActions = Record<MenuItem, () => void>;

/**
 * Acts on the app menu's About, Open Reference, and Copy Link, which reach
 * the front end as events because a menu shortcut takes its key before the
 * webview sees it. Returns a function that stops listening.
 */
export function listenForMenu(actions: MenuActions): () => void {
	if (typeof window === 'undefined' || !('__TAURI_INTERNALS__' in window)) return () => {};
	const pending = onMenu((item) => actions[item]?.());
	return () => void pending.then((stop) => stop()).catch(() => {});
}
