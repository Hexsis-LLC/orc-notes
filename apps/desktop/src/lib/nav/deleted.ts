// Leaving a deleted workspace (workspace-delete FR-020): the one place every
// command's WORKSPACE_DELETED goes. Whoever deleted it, the app's Settings,
// the CLI in another process, or another machine, a view of it goes back to
// the workspace list, a toast says so once, and what the app remembered for
// it, its view and its maps' pan and zoom, is forgotten, so a new workspace
// of the same name starts fresh. A route to it does the same, never an error
// screen, and an `orcnotes://` reference to it opens the workspace list.

import { goto } from '$app/navigation';
import type { ApiError } from '$lib/api/errors';
import { resolve } from '$app/paths';
import { forgetWorkspace } from '$lib/prefs/preferences.svelte';
import { workspaceKey } from './machine';
import { toasts } from './toasts.svelte';

/** The deletes this run has said in a toast, each by its workspace and time. */
const said = new Set<string>();

/** Lets the next delete say itself again, for tests. */
export function forgetFollowedDeletes(): void {
	said.clear();
}

/**
 * Whether the app path `path` opens the workspace `name`: this machine's
 * under `/w/`, or, with `machine`, that machine's under `/m/<machine>/w/`
 * (sync-service FR-030).
 */
export function opensWorkspace(path: string, name: string, machine: string | null = null): boolean {
	const url = new URL(path, 'http://app');
	const base = machine ? `/m/${encodeURIComponent(machine)}/w/` : '/w/';
	const prefix = `${base}${encodeURIComponent(name)}`;
	return url.pathname === prefix || url.pathname.startsWith(`${prefix}/`);
}

/**
 * Follows the delete a refusal names, and returns whether it left the
 * current route for the workspace list, so a view of the deleted workspace
 * stays loading in place of an error. Any other refusal is left alone, and
 * gives false. `machine` is the machine the refused read named, whose
 * workspace went, or null for this machine's.
 */
export function followDelete(error: ApiError, machine: string | null = null): boolean {
	if (error.code !== 'WORKSPACE_DELETED') return false;
	const name = error.details?.workspace;
	if (typeof name !== 'string') return false;
	forgetWorkspace(workspaceKey(name, machine));
	sayDeleted(error, machine);
	if (!opensWorkspace(window.location.pathname, name, machine)) return false;
	void goto(resolve('/'), { replaceState: true });
	return true;
}

/**
 * Says in a toast that the workspace a refusal names was deleted, once per
 * delete, by its workspace, machine and time; with `always`, every time,
 * for a person who opened it and would otherwise see nothing happen.
 */
export function sayDeleted(error: ApiError, machine: string | null = null, always = false): void {
	const name = error.details?.workspace;
	if (typeof name !== 'string') return;
	const at = error.details?.deleted_at;
	const key = `${machine ?? ''}\n${name}\n${typeof at === 'string' ? at : ''}`;
	if (said.has(key) && !always) return;
	said.add(key);
	toasts.show(`The workspace ${name} was deleted`);
}
