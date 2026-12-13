import { resolve } from '$lib/nav/route';
import { lastView } from '$lib/prefs/preferences.svelte';

/**
 * The map an entry has its card on, opened centred on that card (FR-033): a
 * child's card is on its parent's own map, and a top-level entry's is on the
 * workspace map.
 */
export function mapPlaceHref(workspace: string, entry: string, parent: string | null): string {
	const map = parent
		? resolve('/w/[workspace]/map/entry/[entry]', { workspace, entry: parent })
		: resolve('/w/[workspace]/map', { workspace });
	return `${map}?focus=${encodeURIComponent(entry)}`;
}

/**
 * Where an entry has its place in the view its workspace opens in (FR-041):
 * its card on the map it's in, or its row in the list or its card in
 * Kanban, so the owner's own view is where a link lands and Back returns.
 */
export function placeHref(workspace: string, entry: string, parent: string | null): string {
	const view = lastView(workspace);
	if (view === 'list') return resolve('/w/[workspace]/list', { workspace });
	if (view === 'kanban') return resolve('/w/[workspace]/kanban', { workspace });
	return mapPlaceHref(workspace, entry, parent);
}
