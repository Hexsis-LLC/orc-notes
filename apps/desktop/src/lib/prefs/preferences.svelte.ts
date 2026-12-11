/**
 * The app's view preferences on this machine (FR-008, FR-026, FR-032), kept in
 * the webview's storage. A storage failure falls back to the defaults: the
 * list view, dismissed fog hidden, the map's key closed, each map fitted, and
 * the sidebar 240 px wide. No preference is part of any reference.
 */
import { isCamera, type Camera } from '$lib/components/map/camera';
import { keyFor, splitKey, workspaceKey } from '$lib/nav/machine';

export type EntriesView = 'list' | 'map' | 'kanban';

const views: readonly EntriesView[] = ['list', 'map', 'kanban'];
const viewKey = (workspace: string) => `orcnotes.view.${workspace}`;
const fogKey = 'orcnotes.showDismissedFog';
const mapKeyKey = 'orcnotes.showMapKey';
const cameraKey = (map: string) => `orcnotes.camera.${map}`;
const movedNoticeKey = 'orcnotes.dataMoveNoticeDismissed';
/** The delete whose state a workspace made since under its name has had forgotten. */
const forgotKey = (workspace: string) => `orcnotes.forgot.${workspace}`;
const sidebarWidthKey = 'orcnotes.sidebarWidth';

function read(key: string): string | null {
	try {
		return localStorage.getItem(key);
	} catch {
		return null;
	}
}

function write(key: string, value: string): void {
	try {
		localStorage.setItem(key, value);
	} catch {
		// Storage is unavailable: the preference lasts until the app closes.
	}
}

/**
 * The view a workspace opens in: the last one used there, or the list.
 * `workspace` is its key, which names another machine's.
 */
export function lastView(workspace: string): EntriesView {
	const stored = read(viewKey(workspace));
	return (views as readonly string[]).includes(stored ?? '') ? (stored as EntriesView) : 'list';
}

export function rememberView(workspace: string, view: EntriesView): void {
	write(viewKey(workspace), view);
}

function remove(key: string): void {
	try {
		localStorage.removeItem(key);
	} catch {
		// Storage is unavailable: nothing was kept to remove.
	}
}

/**
 * Forgets everything the webview's storage keeps for a deleted workspace,
 * by its key: the view it opens in (`orcnotes.view.<key>`) and every map's
 * pan and zoom in it (`orcnotes.camera.<key>`, and `/entry/<id>` and
 * `/session/<name>` under it). A new workspace of the same name starts
 * fresh, and the deleted one's entry IDs and session names leave the
 * storage (workspace-delete FR-020, FR-024). A storage failure changes
 * nothing and never stops the delete.
 */
export function forgetWorkspace(workspace: string): void {
	remove(viewKey(workspace));
	remove(forgotKey(workspace));
	const camera = cameraKey(workspace);
	let keys: string[] = [];
	try {
		keys = Object.keys(localStorage);
	} catch {
		// Storage is unavailable: nothing was kept to remove.
	}
	for (const key of keys) {
		if (key === camera || key.startsWith(`${camera}/`)) remove(key);
	}
}

/**
 * Forgets what the storage keeps for each workspace the record of
 * deletions names, by its key (workspace-delete FR-020). Names are unique
 * within a machine's database and within a copy, so a workspace the list
 * holds under a deleted key arrived after that delete, made anew or renamed
 * into the name, maybe while the app didn't run: it has what was stored
 * forgotten once, the first time the app lists it, and
 * `orcnotes.forgot.<key>` marks that delete, by its time, as done, so the
 * new workspace's own choices stick and a later delete forgets again.
 * No clocks are compared: another machine's delete is recorded at the time
 * this machine applied it.
 */
export function forgetDeleted(
	deleted: { workspace: string; machine: string | null; deleted_at: string }[],
	cards: Parameters<typeof keyFor>[0][]
): void {
	for (const { workspace, machine, deleted_at } of deleted) {
		const key = workspaceKey(workspace, machine);
		if (!cards.some((listed) => keyFor(listed) === key)) {
			forgetWorkspace(key);
		} else if (read(forgotKey(key)) !== deleted_at) {
			forgetWorkspace(key);
			write(forgotKey(key), deleted_at);
		}
	}
}

/**
 * Moves the view remembered for a workspace's former name to its name now,
 * unless the new name has its own, and forgets the former name's
 * (workspace-rename FR-019). A storage failure changes nothing.
 */
export function moveView(from: string, to: string): void {
	const stored = read(viewKey(from));
	if (stored === null) return;
	if (read(viewKey(to)) === null) write(viewKey(to), stored);
	remove(viewKey(from));
}

/**
 * Moves each workspace's former names' remembered views to its name now.
 * Views are kept by workspace key, so another machine's rename moves only
 * that machine's view, never this machine's for a workspace of the same
 * name (sync-service FR-030).
 */
export function moveViews(
	cards: {
		name: string;
		former_names?: string[];
		read_only?: boolean;
		machine?: { id: string } | null;
	}[]
): void {
	for (const card of cards) {
		const key = keyFor(card);
		const { machine } = splitKey(key);
		for (const former of card.former_names ?? []) moveView(workspaceKey(former, machine), key);
	}
}

class FogPreference {
	show = $state(read(fogKey) === 'true');

	set(show: boolean): void {
		this.show = show;
		write(fogKey, String(show));
	}
}

/** Whether the map and entry detail show dismissed fog; off by default. */
export const dismissedFog = new FogPreference();

class MapKeyPreference {
	show = $state(read(mapKeyKey) === 'true');

	set(show: boolean): void {
		this.show = show;
		write(mapKeyKey, String(show));
	}
}

/** Whether the map's key is open; closed by default. */
export const mapKey = new MapKeyPreference();

/** Where a map was last panned and zoomed to on this machine, or null. */
export function rememberedCamera(map: string): Camera | null {
	try {
		const stored: unknown = JSON.parse(read(cameraKey(map)) ?? 'null');
		return isCamera(stored) ? { x: stored.x, y: stored.y, zoom: stored.zoom } : null;
	} catch {
		return null;
	}
}

export function rememberCamera(map: string, camera: Camera): void {
	write(cameraKey(map), JSON.stringify({ x: camera.x, y: camera.y, zoom: camera.zoom }));
}

class MovedNoticePreference {
	dismissed = $state(read(movedNoticeKey));

	/** Whether the notice for the move recorded at `movedAt` still shows. */
	shows(movedAt: string): boolean {
		return this.dismissed !== movedAt;
	}

	dismiss(movedAt: string): void {
		this.dismissed = movedAt;
		write(movedNoticeKey, movedAt);
	}
}

/**
 * Whether the workspace list still shows the notice that the data moved
 * from OR Notes (rename track FR-005): until it's dismissed, once per move.
 */
export const movedNotice = new MovedNoticePreference();

/**
 * The sidebar's width beside the main column, in px. At 200 px its labels,
 * the workspace names, and their counts still fit, with a workspace's
 * machine name truncating first, and Open reference keeps its placeholder;
 * past 420 px the sidebar only takes room from the work it shows.
 */
export const SIDEBAR_WIDTH = { min: 200, default: 240, max: 420 } as const;

/** `width` rounded to a whole pixel and kept within the sidebar's bounds. */
export function clampSidebarWidth(width: number, max: number = SIDEBAR_WIDTH.max): number {
	return Math.round(Math.min(max, Math.max(SIDEBAR_WIDTH.min, width)));
}

/**
 * The sidebar width remembered on this machine, or the default when none is,
 * or what's stored isn't a whole number within the bounds.
 */
export function storedSidebarWidth(): number {
	const stored = Number(read(sidebarWidthKey) ?? Number.NaN);
	return Number.isInteger(stored) && stored >= SIDEBAR_WIDTH.min && stored <= SIDEBAR_WIDTH.max
		? stored
		: SIDEBAR_WIDTH.default;
}

export class SidebarWidthPreference {
	width = $state(storedSidebarWidth());

	/** Shows `width` while a drag runs, without remembering it yet. */
	preview(width: number): void {
		this.width = clampSidebarWidth(width);
	}

	/** Shows `width` and remembers it. */
	set(width: number): void {
		this.preview(width);
		write(sidebarWidthKey, String(this.width));
	}
}

/** How wide the person made the sidebar; 240 px by default. */
export const sidebarWidth = new SidebarWidthPreference();
