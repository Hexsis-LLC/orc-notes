// Stopping a listener fails only when the IPC behind it is already gone (the
// window closing, or a test's mocks cleared); nothing is left to stop then.
import { getCurrent } from '@tauri-apps/plugin-deep-link';
import { onOpenReference } from '$lib/api';
import { openReference } from './open';

/**
 * Routes every orcnotes:// reference macOS opens, and an old ornotes:// one,
 * through the same router as
 * the Open reference field (ADR 0009): the one that launched the app, which
 * arrived before anything listened, then each one opened while it runs.
 * Returns a function that stops it.
 */
export function listenForDeepLinks(): () => void {
	if (typeof window === 'undefined' || !('__TAURI_INTERNALS__' in window)) return () => {};
	const pending = onOpenReference((reference) => void openReference(reference));
	void getCurrent()
		.then((urls) => {
			for (const url of urls ?? []) {
				if (url.startsWith('orcnotes://') || url.startsWith('ornotes://')) void openReference(url);
			}
		})
		.catch(() => {});
	return () => void pending.then((stop) => stop()).catch(() => {});
}
