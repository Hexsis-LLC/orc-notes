// Lineage breadcrumbs (FR-038): where you are, as the workspace, the view,
// each entry in the "part of" chain, and the current entry or map. Every
// crumb but the last goes up a level, and names the place it returns to, so
// the page it opens shows that place highlighted.

import { resolve } from '$lib/nav/route';
import { nameOf } from './machine';
import type { Crumb } from './current.svelte';
import { placeKey } from './places';

/** An entry as a lineage names it. */
export type Link = {
	id: string;
	title: string;
	parent: string | null;
	/** What's inside it, for the waiting count on its crumb (FR-040). */
	rollup?: { waiting: unknown[] } | null;
};

/** The views a lineage can pass through. */
export type LineageView = 'map' | 'list' | 'kanban';

const viewLabels: Record<LineageView, string> = { map: 'Map', list: 'List', kanban: 'Kanban' };

/** The workspace's crumb, which opens its remembered view. */
export function workspaceCrumb(workspace: string): Crumb {
	return { label: nameOf(workspace), href: resolve('/w/[workspace]', { workspace }) };
}

/**
 * The chain from the outermost entry down to `id`, by each entry's parent:
 * `[e4, e50]` for e50 inside e4. A missing entry or a loop ends it.
 */
export function chainTo(id: string, find: (id: string) => Link | undefined): Link[] {
	const chain: Link[] = [];
	// A throwaway guard against a parent loop, not state.
	const seen = new Set<string>();
	let next = find(id);
	while (next && !seen.has(next.id)) {
		seen.add(next.id);
		chain.unshift(next);
		next = next.parent ? find(next.parent) : undefined;
	}
	return chain;
}

const place = (workspace: string, entry: Link) => ({
	key: placeKey(workspace, entry.id),
	label: `${entry.id}, ${entry.title}`
});

/** A map's route that opens centred on an entry's card. */
function centredOn(href: string, entry: string): string {
	return `${href}?focus=${encodeURIComponent(entry)}`;
}

/**
 * The lineage of an entry, or of its own map: the workspace, the view, each
 * parent in `chain`, which ends with the entry itself, and the entry, last.
 * Going up the view or a parent shows the level below highlighted: on the
 * map, the card of the entry you came from; in the list or Kanban, the entry
 * itself.
 */
export function entryLineage(workspace: string, chain: Link[], view: LineageView): Crumb[] {
	const current = chain.at(-1);
	if (!current) return [workspaceCrumb(workspace)];
	const top = chain[0];
	const viewCrumb: Crumb =
		view === 'map'
			? {
					label: viewLabels.map,
					href: centredOn(resolve('/w/[workspace]/map', { workspace }), top.id),
					place: place(workspace, top)
				}
			: {
					label: viewLabels[view],
					href:
						view === 'list'
							? resolve('/w/[workspace]/list', { workspace })
							: resolve('/w/[workspace]/kanban', { workspace }),
					place: place(workspace, current)
				};
	const parents: Crumb[] = chain.slice(0, -1).map((parent, i) => ({
		id: parent.id,
		label: parent.title,
		waiting: parent.rollup?.waiting.length ?? 0,
		href: levelOf(workspace, parent.id, chain[i + 1].id, view),
		place: place(workspace, chain[i + 1])
	}));
	return [
		workspaceCrumb(workspace),
		viewCrumb,
		...parents,
		{ id: current.id, label: current.title, waiting: current.rollup?.waiting.length ?? 0 }
	];
}

/**
 * The level a parent opens in a view, showing the child below it: on the
 * map, the parent's own map centred on the child; in the list or Kanban,
 * the view filtered to the parent's children (FR-041).
 */
export function levelOf(
	workspace: string,
	parent: string,
	child: string,
	view: LineageView
): string {
	if (view === 'map')
		return centredOn(
			resolve('/w/[workspace]/map/entry/[entry]', { workspace, entry: parent }),
			child
		);
	const path =
		view === 'list'
			? resolve('/w/[workspace]/list', { workspace })
			: resolve('/w/[workspace]/kanban', { workspace });
	return `${path}?parent=${encodeURIComponent(parent)}`;
}

/**
 * The lineage of a list or Kanban view filtered to a parent's children: the
 * workspace, the view, each of the parent's own parents, and the parent,
 * last, whose children are showing (FR-041). Until `links` holds the parent,
 * it names the workspace, the view, and the parent's ID.
 */
export function childrenLineage(
	workspace: string,
	parent: string,
	links: Record<string, Link>,
	view: Exclude<LineageView, 'map'>
): Crumb[] {
	const chain = chainTo(parent, (id) => links[id]);
	return chain.length > 0
		? entryLineage(workspace, chain, view)
		: [{ label: nameOf(workspace) }, { label: viewLabels[view] }, { id: parent, label: '' }];
}

/** How many crumbs show before the middle ones fold into a menu. */
export const SHOWN_CRUMBS = 4;

/**
 * How many crumbs show in a breadcrumb `width` px wide: all four in a wide
 * toolbar, then the first and the current one, then only the current one, so
 * a narrow window still shows where you are (desktop-layout-linux FR-009).
 */
export function crumbsShown(width: number): number {
	return width >= 360 ? SHOWN_CRUMBS : width >= 200 ? 2 : 1;
}

/**
 * Whether a breadcrumb `width` px wide has room for the "…" menu's waiting
 * mark. Below it the menu shows "…" alone, still naming what waits on you
 * in its accessible name, so the current crumb keeps its room.
 */
export function crumbsFoldMarksWaiting(width: number): boolean {
	return width >= 160;
}

/**
 * Folds a long breadcrumb, as a macOS path control does: past `shown`
 * crumbs, the first crumb and the last two show, or the first and the last,
 * or the last alone, and the ones between go into a menu.
 */
export function foldCrumbs(
	crumbs: Crumb[],
	shown = SHOWN_CRUMBS
): { first: Crumb[]; hidden: Crumb[]; last: Crumb[] } {
	if (crumbs.length <= shown) return { first: crumbs, hidden: [], last: [] };
	const first = shown >= 2 ? 1 : 0;
	const last = shown >= SHOWN_CRUMBS ? 2 : 1;
	return {
		first: crumbs.slice(0, first),
		hidden: crumbs.slice(first, -last),
		last: crumbs.slice(-last)
	};
}
