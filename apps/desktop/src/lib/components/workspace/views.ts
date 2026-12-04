import { resolve } from '$lib/nav/route';
import type { IconName } from '../icons';

/** The tabs of a workspace: its entry views, its activity, its instructions, and a session's log. */
export type WorkspaceTab = 'list' | 'map' | 'kanban' | 'activity' | 'instructions' | 'log';

export const tabs: { id: Exclude<WorkspaceTab, 'log'>; label: string; icon: IconName }[] = [
	{ id: 'list', label: 'List', icon: 'list' },
	{ id: 'map', label: 'Map', icon: 'map' },
	{ id: 'kanban', label: 'Kanban', icon: 'kanban' },
	{ id: 'activity', label: 'Activity', icon: 'activity' },
	{ id: 'instructions', label: 'Instructions', icon: 'book' }
];

/** The tab a route belongs to, or null for a page outside the tabs (entry detail). */
export function tabFor(routeId: string | null): WorkspaceTab | null {
	switch (routeId) {
		case '/w/[workspace]/list':
			return 'list';
		case '/w/[workspace]/map':
		case '/w/[workspace]/map/session/[session]':
		case '/w/[workspace]/map/entry/[entry]':
			return 'map';
		case '/w/[workspace]/kanban':
			return 'kanban';
		case '/w/[workspace]/activity':
			return 'activity';
		case '/w/[workspace]/instructions':
			return 'instructions';
		case '/w/[workspace]/session/[session]/log':
			return 'log';
		default:
			return null;
	}
}

/** The path of a tab, without search parameters. */
export function tabPath(workspace: string, tab: Exclude<WorkspaceTab, 'log'>): string {
	switch (tab) {
		case 'list':
			return resolve('/w/[workspace]/list', { workspace });
		case 'map':
			return resolve('/w/[workspace]/map', { workspace });
		case 'kanban':
			return resolve('/w/[workspace]/kanban', { workspace });
		case 'activity':
			return resolve('/w/[workspace]/activity', { workspace });
		case 'instructions':
			return resolve('/w/[workspace]/instructions', { workspace });
	}
}

export function logPath(workspace: string, session: string): string {
	return resolve('/w/[workspace]/session/[session]/log', { workspace, session });
}

/**
 * The search string a tab keeps when the person switches to it: the entry
 * views keep every filter, the activity feed keeps only the session, and
 * the instructions keep none.
 */
export function tabSearch(tab: Exclude<WorkspaceTab, 'log'>, params: URLSearchParams): string {
	if (tab === 'instructions') return '';
	if (tab === 'activity') {
		const session = params.get('session');
		return session ? `?${new URLSearchParams({ session })}` : '';
	}
	const search = params.toString();
	return search ? `?${search}` : '';
}
