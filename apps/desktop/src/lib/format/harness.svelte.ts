import { onMount } from 'svelte';
import { api, live, onSyncChanged, type Harness, type LiveQuery } from '$lib/api';

/** The built-in harnesses' names, which hold before the list is read. */
const builtIn: Record<string, string> = {
	'claude-code': 'Claude Code',
	codex: 'Codex',
	antigravity: 'Antigravity',
	'grok-build': 'Grok Build',
	't3-code': 'T3 Code'
};

/** Where the harness list comes from: the app's live read, or a list given outright. */
const source = $state<{ query: LiveQuery<{ harnesses: Harness[] }> | null; given: Harness[] }>({
	query: null,
	given: []
});

/** Holds `harnesses` as the list, in place of any live read: for tests and previews. */
export function setHarnesses(harnesses: Harness[]): void {
	source.query = null;
	source.given = harnesses;
}

/**
 * The name people read for a harness ID: its display name from the
 * harness list, or the ID itself when the list doesn't hold it (FR-027).
 */
export function harnessName(harness: string): string {
	const known = source.query?.value?.harnesses ?? source.given;
	return known.find(({ id }) => id === harness)?.name ?? builtIn[harness] ?? harness;
}

const conjunction = new Intl.ListFormat('en-US');

/** The names of several harnesses as people read them: `Codex, Antigravity, and Grok Build`. */
export function harnessNames(harnesses: string[]): string {
	return conjunction.format(harnesses.map(harnessName));
}

/**
 * Reads the harness list once, and again on data-changed, refresh, and
 * sync-changed, so every harness shows by its display name (FR-026). Call
 * it once, from the root layout's script.
 */
export function followHarnesses(): void {
	const query = live(() => api.harnesses());
	source.query = query;
	onMount(() => {
		const pending = onSyncChanged(() => void query.refetch()).catch(() => null);
		// Stopping fails only when the IPC behind it is already gone.
		return () => void pending.then((unlisten) => unlisten?.()).catch(() => {});
	});
}
