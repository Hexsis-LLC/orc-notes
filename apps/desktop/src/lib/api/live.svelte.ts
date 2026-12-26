// Stopping a listener fails only when the IPC behind it is already gone (the
// window closing, or a test's mocks cleared); nothing is left to stop then.
import { SvelteMap } from 'svelte/reactivity';
import { onDataChanged, onRefresh } from './events';
import { ApiError, databaseStateCodes } from './errors';

/** When a live query last received data, for the toolbar's "updated" time. */
class Freshness {
	/** Milliseconds since the epoch, or null before any data arrives. */
	updatedAt = $state<number | null>(null);
	/**
	 * Each live query on screen whose last read failed, with its message, in
	 * the order they failed, so the reason given is one still failing.
	 */
	#failing = new SvelteMap<object, string>();

	/** Whether a read on screen failed, so its view may show older data. */
	get failing(): boolean {
		return this.#failing.size > 0;
	}

	/** The message of the latest failure still failing, or null. */
	get reason(): string | null {
		return [...this.#failing.values()].at(-1) ?? null;
	}

	/** Records that `query`'s read failed with `message`. */
	failed(query: object, message: string): void {
		this.#failing.delete(query);
		this.#failing.set(query, message);
	}

	/** Records that `query` read again, or went, so it's no longer failing. */
	recovered(query: object): void {
		this.#failing.delete(query);
	}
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
 * keeps its scroll position, focus, and filters. It keeps it when a read
 * fails too, unless what it read was removed for good.
 */
export class LiveQuery<T> {
	value = $state.raw<T | undefined>(undefined);
	error = $state.raw<ApiError | null>(null);
	/** True until the first fetch settles. */
	loading = $state(true);
	/** True while a fetch is in flight, the first or any later one. */
	fetching = $state(false);

	#fetcher: () => Promise<T>;
	#request = 0;

	constructor(fetcher: () => Promise<T>) {
		this.#fetcher = fetcher;
	}

	/** Fetches again; a response to an older request is dropped. */
	async refetch(): Promise<void> {
		const request = ++this.#request;
		let following = false;
		this.fetching = true;
		try {
			const value = await this.#fetcher();
			if (request !== this.#request) return;
			this.value = value;
			this.error = null;
			this.#setFailing(false);
			freshness.updatedAt = Date.now();
		} catch (reason) {
			if (request !== this.#request) return;
			const error = ApiError.from(reason);
			// The follower replaces a route that names a workspace's former
			// name, or, when it left it, a deleted workspace's, so the read is
			// still loading: no error line, and no failure counted
			// (workspace-rename FR-018, workspace-delete FR-020).
			if (error.code === 'WORKSPACE_RENAMED' || error.followed) {
				following = true;
				this.fetching = false;
				return;
			}
			this.error = error;
			// An entry removed for good leaves no text behind, not on an open
			// page either (prune-old-work FR-017).
			if (error.code === 'ENTRY_REMOVED') this.value = undefined;
			// A database that isn't ready isn't stale data: the database
			// screen says so where work is read, and Add a project and
			// Settings, which open without one, aren't "Not up to date"
			// (issue #214).
			this.#setFailing(!databaseStateCodes.includes(error.code), this.error.message);
		} finally {
			if (request === this.#request && !following) {
				this.loading = false;
				this.fetching = false;
			}
		}
	}

	/**
	 * Forgets what it holds, for a new subject (another entry or workspace),
	 * so the view shows loading or the new subject's error, never the old
	 * subject's data. A response still in flight is dropped.
	 */
	reset(): void {
		this.#request += 1;
		this.value = undefined;
		this.error = null;
		this.loading = true;
		this.#setFailing(false);
	}

	/** Takes this query out of the app's failure count when it goes. */
	stop(): void {
		this.#request += 1;
		this.fetching = false;
		this.#setFailing(false);
	}

	#setFailing(failing: boolean, message = ''): void {
		if (failing) freshness.failed(this, message);
		else freshness.recovered(this);
	}
}

const NO_KEY = Symbol('no key');

/**
 * Creates a live query in a component or an effect root. The fetcher's
 * synchronous reads (route parameters, filters) are tracked, so the query
 * fetches again when they change. `key` names its subject, such as an entry
 * or a workspace: when the key changes, the query forgets the old subject's
 * data first, while other changes, such as a filter, keep it on screen until
 * the new data arrives.
 */
export function live<T>(
	fetcher: () => Promise<T>,
	{ key }: { key?: () => unknown } = {}
): LiveQuery<T> {
	const query = new LiveQuery(fetcher);
	let lastKey: unknown = NO_KEY;

	$effect(() => {
		const next = key ? key() : NO_KEY;
		if (lastKey !== NO_KEY && next !== lastKey) query.reset();
		lastKey = next;
		void query.refetch();
	});

	$effect(() => {
		active.add(query as LiveQuery<unknown>);
		if (!inTauri()) {
			return () => {
				active.delete(query as LiveQuery<unknown>);
				query.stop();
			};
		}
		const unlisten = [onDataChanged(() => void query.refetch())];
		return () => {
			active.delete(query as LiveQuery<unknown>);
			query.stop();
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

/**
 * Whether a live query on screen is still reading, its first data or a
 * later read such as a reused page's for a new route, so a place the page
 * will show may not be drawn yet.
 */
export function readsPending(): boolean {
	return [...active].some((query) => query.fetching || query.loading);
}

/** Runs a manual refresh whenever the app menu's Refresh (Cmd+R) fires. */
export function listenForMenuRefresh(handler: () => void): () => void {
	if (!inTauri()) return () => {};
	const pending = onRefresh(handler);
	return () => void pending.then((stop) => stop()).catch(() => {});
}
