// Following a workspace's rename (workspace-rename FR-017 to FR-019): the
// one place every command's WORKSPACE_RENAMED goes, but a reference's, which
// the router follows (open.ts). The app opens the same place under the
// workspace's name now, in place of that history entry, moves the view it
// remembered, and says so once in a toast. A rename is never a delete:
// nothing here says a workspace went.

import { goto } from '$app/navigation';
import type { ApiError } from '$lib/api/errors';
import { moveView } from '$lib/prefs/preferences.svelte';
import { workspaceKey } from './machine';
import { toasts } from './toasts.svelte';

/** The renames this run has said in a toast, each by its names and time. */
const said = new Set<string>();

/** How many reference openings are in flight, which go to their own place. */
let openingReferences = 0;

/**
 * Runs `open`, a reference's opening, with the follower leaving the route
 * to it: the opening retries a former name's reference under the new name
 * and goes there itself, so the two never race.
 */
export async function openingReference<T>(open: () => Promise<T>): Promise<T> {
	openingReferences += 1;
	try {
		return await open();
	} finally {
		openingReferences -= 1;
	}
}

/** Lets the next rename say itself again, for tests. */
export function forgetFollowedRenames(): void {
	said.clear();
}

/**
 * A workspace's former name, its name now, and when it was renamed.
 * `machine` is the name of the other machine whose workspace it is, given
 * only when a reference that names no machine is refused; for any other
 * refusal it's null, even for another machine's workspace.
 */
export type Rename = { from: string; to: string; at: string; machine: string | null };

/** The rename a refusal names, or null. */
export function renameOf(error: ApiError): Rename | null {
	if (error.code !== 'WORKSPACE_RENAMED') return null;
	const from = error.details?.workspace;
	const to = error.details?.now;
	const at = error.details?.renamed_at;
	const machine = error.details?.machine;
	return typeof from === 'string' && typeof to === 'string'
		? {
				from,
				to,
				at: typeof at === 'string' ? at : '',
				machine: typeof machine === 'string' ? machine : null
			}
		: null;
}

/**
 * The app path `path` (with its query and fragment) under the workspace's
 * name now, or null when it doesn't open the workspace `from`. With
 * `machine`, the workspace is that machine's, under `/m/<machine>/w/`
 * (sync-service FR-030); without, this machine's.
 */
export function renamedPath(
	path: string,
	from: string,
	to: string,
	machine: string | null = null
): string | null {
	const url = new URL(path, 'http://app');
	const base = machine ? `/m/${encodeURIComponent(machine)}/w/` : '/w/';
	const prefix = `${base}${encodeURIComponent(from)}`;
	if (url.pathname !== prefix && !url.pathname.startsWith(`${prefix}/`)) return null;
	return `${base}${encodeURIComponent(to)}${url.pathname.slice(prefix.length)}${url.search}${url.hash}`;
}

/**
 * Follows the rename a refusal names: returns false for any other refusal,
 * and does nothing then. `machine` is the machine the refused read named,
 * whose workspace was renamed, or null for this machine's.
 */
export function followRename(error: ApiError, machine: string | null = null): boolean {
	const rename = renameOf(error);
	if (!rename) return false;
	moveView(workspaceKey(rename.from, machine), workspaceKey(rename.to, machine));
	const here = `${window.location.pathname}${window.location.search}${window.location.hash}`;
	const there = openingReferences > 0 ? null : renamedPath(here, rename.from, rename.to, machine);
	// The path is an app route with the workspace's name swapped in; the
	// person stays where they were on the page.
	// eslint-disable-next-line svelte/no-navigation-without-resolve
	if (there) void goto(there, { replaceState: true, keepFocus: true, noScroll: true });
	sayRenamed(rename);
	return true;
}

/** Says a rename in a toast, once each, even a rename back and forth again. */
export function sayRenamed(rename: Rename): void {
	const key = `${rename.from}\n${rename.to}\n${rename.at}`;
	if (said.has(key)) return;
	said.add(key);
	toasts.show(`The workspace ${rename.from} is now ${rename.to}.`);
}
