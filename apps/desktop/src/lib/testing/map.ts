// Shared builders for front-end tests of the map.
import type { FogItem, MapNode, MapResult } from '$lib/api';

export function node(id: string, extra: Partial<MapNode> = {}): MapNode {
	return {
		id,
		title: `Entry ${id}`,
		session: 's1',
		status: 'todo',
		status_group: 'todo',
		needs_human: false,
		has_human_note: false,
		blocked_by: [],
		children: [],
		fog: [],
		...extra
	};
}

export function fog(id: string, extra: Partial<FogItem> = {}): FogItem {
	return {
		id,
		title: `Fog ${id}`,
		session: 's1',
		entry: null,
		created_at: '2026-11-28T00:00:00.000Z',
		updated_at: '2026-11-28T00:00:00.000Z',
		resolution: null,
		resolved_at: null,
		reason: null,
		promoted_entry: null,
		...extra
	};
}

export function sessionMap(entries: MapNode[], sessionFog: FogItem[] = []): MapResult {
	return { scope: 'session', entry: null, sessions: [{ session: 's1', entries, fog: sessionFog }] };
}

/**
 * AC-009's session: e2 is blocked by e1, e3 by e2, e4 has children and a fog
 * item, and a top-level fog item f1 exists.
 */
export const chainSession = sessionMap(
	[
		node('e1', { status_group: 'in_progress', status: 'doing' }),
		node('e2', { blocked_by: ['e1'] }),
		node('e3', { blocked_by: ['e2'] }),
		node('e4', {
			children: [node('e5'), node('e6')],
			fog: [fog('f2', { entry: 'e4' })]
		})
	],
	[fog('f1')]
);
