// Stopping a listener fails only when the IPC behind it is already gone (the
// window closing, or a test's mocks cleared); nothing is left to stop then.
import { getCurrent } from '@tauri-apps/plugin-deep-link';
import { goto } from '$app/navigation';
import { resolve } from '$lib/nav/route';
import { onOpenReference } from '$lib/api';
import { openReference } from './open';

/**
 * The link `orcnotes update` opens to hand the update to the app, outside
 * the workspace namespace (`orcnotes_core::names::UPDATE_LINK`).
 */
const UPDATE_LINK = 'orcnotes://app/update';

/**
 * Opens what a deep link names: Settings at Updates, asked to install the
 * update, for `orcnotes://app/update` (release-homebrew FR-011); any other link
 * as a reference.
 */
function openLink(url: string): void {
	if (url.replace(/\/$/, '') === UPDATE_LINK) {
		void goto(resolve('/about'), { state: { section: 'updates', update: true } });
		return;
	}
	void openReference(url);
}

/**
 * Routes every orcnotes:// reference macOS opens, and an old ornotes:// one,
 * through the same router as the Open reference field (ADR 0009), and
 * `orcnotes://app/update` to Settings: the one that launched the app, which
 * arrived before anything listened, then each one opened while it runs.
 * Returns a function that stops it.
 */
export function listenForDeepLinks(): () => void {
	if (typeof window === 'undefined' || !('__TAURI_INTERNALS__' in window)) return () => {};
	const pending = onOpenReference(openLink);
	void getCurrent()
		.then((urls) => {
			for (const url of urls ?? []) {
				if (url.startsWith('orcnotes://') || url.startsWith('ornotes://')) openLink(url);
			}
		})
		.catch(() => {});
	return () => void pending.then((stop) => stop()).catch(() => {});
}
