/**
 * The app's view preferences on this machine (FR-008, FR-026), kept in the
 * webview's storage. A storage failure falls back to the defaults: the list
 * view, and dismissed fog hidden. Neither preference is part of any reference.
 */
export type EntriesView = 'list' | 'map' | 'kanban';

const views: readonly EntriesView[] = ['list', 'map', 'kanban'];
const viewKey = (workspace: string) => `ornotes.view.${workspace}`;
const fogKey = 'ornotes.showDismissedFog';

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
