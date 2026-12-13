import type { DatabaseStatus } from '$lib/api';

/**
 * The routes that read no work, so they open while the database isn't
 * ready: Add a project, whose prompt the core writes from its options
 * alone, and Settings, whose Sync, updates, versions, and General read the
 * data folder's files and the app itself (issue #214). Settings ›
 * Workspaces says there are none yet, and Sync waits for the database the
 * CLI creates.
 */
const readsNoWork = new Set(['/add-project', '/about']);

/**
 * Whether the database screen stands in for the page at `route`: on every
 * page that reads work while the database isn't ready, and on every page
 * while the data folder itself can't be reached yet (`blocked`), since
 * Settings reads its files too.
 */
export function databaseStandsIn(
	status: DatabaseStatus | null | undefined,
	route: string | null
): boolean {
	if (!status || status.state === 'ready') return false;
	if (status.state === 'blocked') return true;
	return !readsNoWork.has(route ?? '');
}
