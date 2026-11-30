/**
 * The app's view preferences on this machine (FR-008, FR-026, FR-032), kept in
 * the webview's storage. A storage failure falls back to the defaults: the
 * list view, dismissed fog hidden, the map's key closed, and each map fitted. No preference is part
 * of any reference.
 */
import { isCamera, type Camera } from '$lib/components/map/camera';

export type EntriesView = 'list' | 'map' | 'kanban';

const views: readonly EntriesView[] = ['list', 'map', 'kanban'];
const viewKey = (workspace: string) => `orcnotes.view.${workspace}`;
const fogKey = 'orcnotes.showDismissedFog';
const mapKeyKey = 'orcnotes.showMapKey';
const cameraKey = (map: string) => `orcnotes.camera.${map}`;
const movedNoticeKey = 'orcnotes.dataMoveNoticeDismissed';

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

/** The view a workspace opens in: the last one used there, or the list. */
export function lastView(workspace: string): EntriesView {
	const stored = read(viewKey(workspace));
	return (views as readonly string[]).includes(stored ?? '') ? (stored as EntriesView) : 'list';
}

export function rememberView(workspace: string, view: EntriesView): void {
	write(viewKey(workspace), view);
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
