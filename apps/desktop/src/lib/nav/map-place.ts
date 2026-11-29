import { resolve } from '$app/paths';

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
