import { api } from '$lib/api';
import { currentPlatform, setPlatform } from '$lib/platform';

// A single-page app inside Tauri's webview: nothing renders on a server and
// nothing is prerendered (FR-001).
export const ssr = false;
export const prerender = false;

export async function load() {
	// In `pnpm dev` outside Tauri, show invented sample data (never in a build).
	if (import.meta.env.DEV && !('__TAURI_INTERNALS__' in window)) {
		const fixtures = await import('$lib/api/fixtures/index');
		fixtures.installFixtures();
		const params = new URL(location.href).searchParams;
		if (params.get('theme') === 'light') document.documentElement.dataset.theme = 'light';
		// The layout tests open each view as Linux reports it, and each
		// database screen, from the URL.
		if (params.get('platform') === 'linux') fixtures.setFixturePlatform('linux');
		const database = params.get('database');
		if (database === 'missing' || database === 'older' || database === 'newer')
			fixtures.setFixtureDatabase(database);
		// A copy of another machine stopped, for the layout tests of issue #114.
		if (params.get('sync') === 'stopped') fixtures.setFixtureSyncStopped(true);
		// This machine's orc-notes shared with other machines, and the sync
		// conflicts and stopped workspaces it holds (sync-service FR-042).
		const shared = params.get('shared');
		if (shared === 'yes' || shared === 'many') fixtures.setFixtureShared(shared);
		if (params.get('sync') === 'conflicts') fixtures.setFixtureSyncConflicts(true);
		// A delete waiting unsent, and a delete refused, for the workspace-delete screenshots.
		if (params.get('sync') === 'unsent') fixtures.setFixtureDeletesUnsent(true);
		if (params.get('delete') === 'refused') fixtures.setFixtureDeleteRefused(true);
		// Instructions kept from a machine the sync service no longer lists.
		if (params.get('instructions') === 'removed') fixtures.setFixtureRemovedMachine(true);
		// A newer release the last check found, which the sidebar offers, and
		// a Check now slow enough to see it working.
		if (params.get('update') === 'newer') fixtures.setFixtureNewerRelease(true);
		if (params.get('check') === 'slow') fixtures.setFixtureSlowCheck(true);
		// A Linux desktop with no bar showing the tray icon, where closing quits.
		if (params.get('tray') === 'none') fixtures.setFixtureNoTray(true);
	}
	// The platform picks the shortcuts and how they read, so it's known
	// before anything renders; without an answer the app keeps macOS's.
	const reported = await api.platform().catch(() => null);
	setPlatform(reported?.platform ?? currentPlatform());
	return {};
}
