// Leaving a deleted workspace (workspace-delete FR-020): the one place every
// command's WORKSPACE_DELETED goes. Whoever deleted it, the app's Settings,
// the CLI in another process, or another machine, a view of it goes back to
// the workspace list, a toast says so once, and the view the app remembered
// for it is forgotten, so a new workspace of the same name opens in the list.
// A route or `orcnotes://` reference to it does the same, never an error
// screen.

import { goto } from '$app/navigation';
import type { ApiError } from '$lib/api/errors';
import { resolve } from '$app/paths';
import { forgetView } from '$lib/prefs/preferences.svelte';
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
 * Follows the delete a refusal names: returns false for any other refusal,
 * and does nothing then. `machine` is the machine the refused read named,
 * whose workspace went, or null for this machine's.
 */
export function followDelete(error: ApiError, machine: string | null = null): boolean {
	if (error.code !== 'WORKSPACE_DELETED') return false;
	const name = error.details?.workspace;
	if (typeof name !== 'string') return false;
	forgetView(workspaceKey(name, machine));
	if (opensWorkspace(window.location.pathname, name, machine)) {
		void goto(resolve('/'), { replaceState: true });
	}
	const at = error.details?.deleted_at;
	const key = `${machine ?? ''}\n${name}\n${typeof at === 'string' ? at : ''}`;
	if (!said.has(key)) {
		said.add(key);
		toasts.show(`The workspace ${name} was deleted`);
	}
	return true;
}
