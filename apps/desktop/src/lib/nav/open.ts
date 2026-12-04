import { goto } from '$app/navigation';
import { writeText } from '@tauri-apps/plugin-clipboard-manager';
import { toasts } from './toasts.svelte';
import { api, ApiError } from '$lib/api';
import { openingReference, renameOf } from './renamed';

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
	return openingReference(() => open(text, null));
}

/**
 * Opens `text`; `explained` is the old OR Notes link it came from, when a
 * retry under a workspace's new name opens it, so that link is still
 * explained.
 */
async function open(
	text: string,
	explained: string | null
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
	const rewritten = rewriteOldReference(reference) ?? explained;
	const resolving = rewriteOldReference(reference) ?? reference;
	try {
		const { route, notice } = await api.resolveReference(resolving);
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
		// A reference to a workspace's former name opens the same place under
		// its name now; the client's follower says so (workspace-rename
		// FR-018).
		const rename = renameOf(error);
		if (rename) {
			const now = renamedReference(resolving, rename.from, rename.to);
			// An old link stays explained, its new link naming the new name.
			if (now) return open(now, rewritten ? now : null);
		}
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

/**
 * The same reference naming the workspace `to` where it named `from`, or
 * null when its workspace isn't `from`.
 */
export function renamedReference(reference: string, from: string, to: string): string | null {
	const prefix = `orcnotes://${from}`;
	if (!reference.startsWith(prefix)) return null;
	const rest = reference.slice(prefix.length);
	if (rest !== '' && !/^[/?#]/.test(rest)) return null;
	return `orcnotes://${to}${rest}`;
}
