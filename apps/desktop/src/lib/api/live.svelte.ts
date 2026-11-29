// Stopping a listener fails only when the IPC behind it is already gone (the
// window closing, or a test's mocks cleared); nothing is left to stop then.
import { onDataChanged, onRefresh } from './events';
import { ApiError } from './errors';

/** When a live query last received data, for the toolbar's "updated" time. */
class Freshness {
	/** Milliseconds since the epoch, or null before any data arrives. */
	updatedAt = $state<number | null>(null);
}

export const freshness = new Freshness();

/** The live queries on screen now, so a manual refresh can re-read them all. */
// A registry nothing renders from, so it needn't be reactive.
// eslint-disable-next-line svelte/prefer-svelte-reactivity
const active = new Set<LiveQuery<unknown>>();

function inTauri(): boolean {
	return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
}

/**
 * The data one view shows, kept current (FR-019, FR-027, ADR 0008). It
 * fetches once, again on every `data-changed` event, and again on a manual
 * refresh. While it fetches again it keeps the value it has, so the view
 * keeps its scroll position, focus, and filters.
 */
export class LiveQuery<T> {
	value = $state.raw<T | undefined>(undefined);
	error = $state.raw<ApiError | null>(null);
	/** True until the first fetch settles. */
	loading = $state(true);

	#fetcher: () => Promise<T>;
	#request = 0;

	constructor(fetcher: () => Promise<T>) {
		this.#fetcher = fetcher;
	}

	/** Fetches again; a response to an older request is dropped. */
	async refetch(): Promise<void> {
		const request = ++this.#request;
		try {
			const value = await this.#fetcher();
			if (request !== this.#request) return;
			this.value = value;
			this.error = null;
			freshness.updatedAt = Date.now();
		} catch (reason) {
			if (request !== this.#request) return;
			this.error = ApiError.from(reason);
		} finally {
			if (request === this.#request) this.loading = false;
		}
	}
}

/**
 * Creates a live query in a component or an effect root. The fetcher's
 * synchronous reads (route parameters, filters) are tracked, so the query
 * fetches again when they change.
 */
export function live<T>(fetcher: () => Promise<T>): LiveQuery<T> {
	const query = new LiveQuery(fetcher);

	$effect(() => {
		void query.refetch();
	});

	$effect(() => {
		active.add(query as LiveQuery<unknown>);
		if (!inTauri()) {
			return () => active.delete(query as LiveQuery<unknown>);
		}
		const unlisten = [onDataChanged(() => void query.refetch())];
		return () => {
			active.delete(query as LiveQuery<unknown>);
			for (const pending of unlisten) void pending.then((stop) => stop()).catch(() => {});
		};
	});

	return query;
}

/**
 * Re-reads every live query on screen: the manual refresh (FR-027). It
 * resolves when they've all settled, or rejects with the first one's error
 * when any read failed, so the refresh never says it's up to date when it
 * isn't. Live updates keep running throughout.
 */
export async function refreshAll(): Promise<void> {
	const queries = [...active];
	await Promise.all(queries.map((query) => query.refetch()));
	const failed = queries.find((query) => query.error);
	if (failed?.error) throw failed.error;
}

/** Runs a manual refresh whenever the app menu's Refresh (Cmd+R) fires. */
export function listenForMenuRefresh(handler: () => void): () => void {
	if (!inTauri()) return () => {};
	const pending = onRefresh(handler);
	return () => void pending.then((stop) => stop()).catch(() => {});
}
