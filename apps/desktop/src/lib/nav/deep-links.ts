// Stopping a listener fails only when the IPC behind it is already gone (the
// window closing, or a test's mocks cleared); nothing is left to stop then.
import { onOpenReference } from '$lib/api';
import { openReference } from './open';

/**
 * Routes every ornotes:// reference macOS opens through the same router as
 * the Open reference field (ADR 0009). Returns a function that stops it.
 */
export function listenForDeepLinks(): () => void {
	if (typeof window === 'undefined' || !('__TAURI_INTERNALS__' in window)) return () => {};
	const pending = onOpenReference((reference) => void openReference(reference));
	return () => void pending.then((stop) => stop()).catch(() => {});
}
