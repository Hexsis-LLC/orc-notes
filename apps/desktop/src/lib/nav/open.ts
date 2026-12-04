import { goto } from '$app/navigation';
import { writeText } from '@tauri-apps/plugin-clipboard-manager';
import { toasts } from './toasts.svelte';
import { api, ApiError } from '$lib/api';

/**
 * Whether this run has explained an old link. Stored text keeps old links
 * for good, so the toast shows for the first one only.
 */
let oldLinkExplained = false;

/** Lets the next old link explain itself again, for tests. */
export function forgetOldLinkExplained(): void {
	oldLinkExplained = false;
}

/**
 * The one router every reference goes through: the Open reference field,
 * a deep link, and an orcnotes:// link in Markdown (ADR 0009). The core
 * parses and resolves the reference, then the app goes to its route. On
 * failure the current view stays as it was and the error comes back.
 */
export async function openReference(
	text: string
): Promise<{ ok: true } | { ok: false; error: ApiError }> {
	const reference = text.trim();
	if (!reference) {
		return {
			ok: false,
			error: new ApiError('INVALID_REFERENCE', 'Paste a reference that starts with orcnotes://.')
		};
	}
	// A link from before the rename to Orc Notes opens the same place, and
	// the person learns the new form once a run, with the new link to copy.
	const rewritten = rewriteOldReference(reference);
	try {
		const { route, notice } = await api.resolveReference(rewritten ?? reference);
		// The route is an app path the backend built from a parsed reference.
		// eslint-disable-next-line svelte/no-navigation-without-resolve
		await goto(route);
		// This machine's workspace opened, and another machine has one of the
		// same name: say which reference opens theirs (sync-service FR-027).
		if (notice) toasts.show(notice, { glyph: 'link' });
		if (rewritten && !oldLinkExplained) {
			oldLinkExplained = true;
			toasts.show('That was an old OR Notes link. Links now start orcnotes://.', {
				glyph: 'link',
				action: {
					label: 'Copy new link',
					run: async () => {
						try {
							await writeText(rewritten);
							toasts.show('Link copied', { glyph: 'link' });
						} catch (reason) {
							toasts.error(`Couldn't copy the link: ${ApiError.from(reason).message}`);
						}
					}
				}
			});
		}
		return { ok: true };
	} catch (reason) {
		const error = ApiError.from(reason);
		// The field shows it inline too; a link from macOS or a note has only this.
		toasts.error(`Couldn't open ${reference}: ${error.message}`);
		return { ok: false, error };
	}
}

/**
 * The same reference with the scheme from before the rename, ornotes://,
 * replaced by orcnotes://, or null when it doesn't have the old scheme.
 */
export function rewriteOldReference(reference: string): string | null {
	return reference.startsWith('ornotes://')
		? `orcnotes://${reference.slice('ornotes://'.length)}`
		: null;
}
