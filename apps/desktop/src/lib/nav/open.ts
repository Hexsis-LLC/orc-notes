import { goto } from '$app/navigation';
import { writeText } from '@tauri-apps/plugin-clipboard-manager';
import { toasts } from './toasts.svelte';
import { api, ApiError, openFailure } from '$lib/api';
import { resolve } from '$app/paths';
import { sayDeleted } from './deleted';
import { moveView } from '$lib/prefs/preferences.svelte';
import { machineOf, workspaceKey } from './machine';
import { openingReference, renameOf, sayRenamed, type Rename } from './renamed';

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
 *
 * `writtenOn` is the other machine, by its global ID, whose text the
 * reference is a link in: one that names no machine opens there when that
 * machine has the workspace (ADR 0025, issue #325).
 */
export async function openReference(
	text: string,
	writtenOn: string | null = null
): Promise<{ ok: true } | { ok: false; error: ApiError }> {
	return openingReference(() => open(text, null, null, writtenOn));
}

/**
 * Opens `text`; `explained` is the old OR Notes link it came from, when a
 * retry under a workspace's new name opens it, so that link is still
 * explained, and `renamed` is the rename that retry follows. A retry names
 * its machine when that's another one, so it passes no `writtenOn`.
 */
async function open(
	text: string,
	explained: string | null,
	renamed: Rename | null = null,
	writtenOn: string | null = null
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
		const { route, notice, elsewhere = [] } = await api.resolveReference(resolving, writtenOn);
		// Only the route says whose workspace was renamed, by its machine's ID,
		// so the view remembered for it moves here, before its new name opens.
		if (renamed) {
			const machine = machineOf(route);
			moveView(workspaceKey(renamed.from, machine), workspaceKey(renamed.to, machine));
		}
		// The route is an app path the backend built from a parsed reference.
		// eslint-disable-next-line svelte/no-navigation-without-resolve
		await goto(route);
		// This machine's workspace opened, and another machine has one of the
		// same name: say which reference opens theirs (sync-service FR-027),
		// and offer to open it (FR-030), one toast for each machine.
		if (notice) sayElsewhere(notice, elsewhere);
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
		// its name now, on the same machine, and a toast says so
		// (workspace-rename FR-018).
		const rename = renameOf(error);
		if (rename) {
			sayRenamed(rename);
			const now = renamedReference(resolving, rename);
			// An old link stays explained, its new link naming the new name.
			if (now) return open(now, rewritten ? now : null, rename);
		}
		// A deleted workspace's reference opens the workspace list, with the
		// toast that says it was deleted every time it's opened, since the
		// list may already show (workspace-delete FR-020). The toast is
		// recorded under the machine the reference names.
		if (error.code === 'WORKSPACE_DELETED') {
			sayDeleted(error, referenceMachine(resolving), true);
			await goto(resolve('/'));
			return { ok: true };
		}
		// The field shows it inline too; a link from macOS or a note has only this.
		toasts.error(openFailure(reference, error));
		return { ok: false, error };
	}
}

/**
 * The notice that another machine has a workspace of the same name, giving
 * every such machine's reference, with an action to open each one there
 * (sync-service FR-027, FR-030): one toast, which stays until it's used or
 * dismissed (review round 2 of #139, L1).
 */
function sayElsewhere(
	notice: string,
	elsewhere: { machine: { id: string; name: string }; reference: string }[]
): void {
	toasts.show(notice, {
		glyph: 'link',
		actions: elsewhere.map((other) => ({
			label: `Open ${other.machine.name}'s`,
			run: async () => {
				await openReference(other.reference);
			}
		}))
	});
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
 * The machine a reference names, as in `orcnotes://<machine>@<name>/…`, or
 * null for this machine's.
 */
export function referenceMachine(reference: string): string | null {
	const holder = reference.replace(/^orcnotes:\/\//, '').split(/[/?#]/, 1)[0];
	const at = holder.indexOf('@');
	return at > 0 ? holder.slice(0, at) : null;
}

/**
 * The same reference naming the workspace's name now where it named its
 * former one, or null when its workspace isn't the renamed one. It stays on
 * the machine it names; one that names none names the renamed workspace's
 * machine, since this machine's own may have the new name (issue #333).
 */
export function renamedReference(
	reference: string,
	{ from, to, machine }: Pick<Rename, 'from' | 'to' | 'machine'>
): string | null {
	const parts = /^orcnotes:\/\/([^/?#@]*@)?([^/?#]*)(.*)$/s.exec(reference);
	// A former name matches ignoring case, as the core's lookup does (#404).
	if (!parts || parts[2].toLowerCase() !== from.toLowerCase()) return null;
	const on = parts[1] ?? (machine ? `${encodeComponent(machine)}@` : '');
	return `orcnotes://${on}${to}${parts[3]}`;
}

/**
 * `text` percent-encoded as the core encodes a reference's component, which
 * also covers the characters `encodeURIComponent` leaves as they are.
 */
function encodeComponent(text: string): string {
	return encodeURIComponent(text).replace(
		/[!'()*]/g,
		(character) => `%${character.charCodeAt(0).toString(16).toUpperCase()}`
	);
}
