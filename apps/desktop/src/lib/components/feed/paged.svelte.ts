import { ApiError, live } from '$lib/api';

type Page<T, C> = {
	items: T[];
	next: C | null;
	/** Whether items older than these may have been removed. */
	olderRemoved?: boolean;
};

/**
 * A feed read in pages of 100 (FR-011, FR-031). The first page is a live
 * query, so new items appear as they're written; older pages load on
 * request and stay until the feed's key (its filter) changes. When the
 * feed's subject changes, the first page is dropped too, so another
 * subject's items never show under this one's heading.
 */
export function pagedFeed<T, C = number>(options: {
	/** Changes when the feed's filter changes; older pages reset with it. */
	key: () => string;
	/** What the feed is of, such as a session; the first page resets with it. */
	subject: () => string;
	/** Reads the page before a cursor, or the newest. */
	load: (before?: C) => Promise<Page<T, C>>;
	id: (item: T) => string | number;
}) {
	const first = live(() => options.load(), { key: options.subject });
	let older = $state.raw<{
		key: string;
		items: T[];
		next: C | null | undefined;
		olderRemoved?: boolean;
	}>({ key: '', items: [], next: undefined });
	/** The key an older page is loading for, or null. */
	let loadingFor = $state<string | null>(null);
	/** The last older page's failure, with the key it was for. */
	let olderFailure = $state.raw<{ key: string; error: ApiError } | null>(null);

	const current = (): typeof older =>
		older.key === options.key() ? older : { key: options.key(), items: [], next: undefined };

	return {
		get loading() {
			return first.loading;
		},
		/** The latest read's failure: the live first page. */
		get error() {
			return first.error;
		},
		/** An older page's failure, for this key only. */
		get olderError(): ApiError | null {
			return olderFailure?.key === options.key() ? olderFailure.error : null;
		},
		get items(): T[] {
			const head = first.value?.items ?? [];
			// A throwaway lookup inside a getter, not state.
			// eslint-disable-next-line svelte/prefer-svelte-reactivity
			const seen = new Set(head.map(options.id));
			return [...head, ...current().items.filter((item) => !seen.has(options.id(item)))];
		},
		get hasMore(): boolean {
			const page = current();
			return (page.next === undefined ? first.value?.next : page.next) != null;
		},
		/** Whether items older than the last page read may have been removed. */
		get olderRemoved(): boolean {
			const page = current();
			return (page.next === undefined ? first.value : page)?.olderRemoved ?? false;
		},
		get loadingMore() {
			return loadingFor === options.key();
		},
		/**
		 * Loads the next older page. Its result or failure is kept only while
		 * the feed's key is still the one it was asked for.
		 */
		async loadMore(): Promise<void> {
			const key = options.key();
			const page = current();
			const cursor = page.next === undefined ? first.value?.next : page.next;
			if (cursor == null || loadingFor === key) return;
			loadingFor = key;
			try {
				const next = await options.load(cursor);
				if (options.key() !== key) return;
				older = {
					key,
					items: [...page.items, ...next.items],
					next: next.next,
					olderRemoved: next.olderRemoved
				};
				olderFailure = null;
			} catch (reason) {
				if (options.key() !== key) return;
				olderFailure = { key, error: ApiError.from(reason) };
			} finally {
				if (loadingFor === key) loadingFor = null;
			}
		}
	};
}

/** Loads more when an element scrolls into view, where the webview can tell. */
export function loadWhenVisible(load: () => void) {
	return (element: HTMLElement) => {
		if (typeof IntersectionObserver === 'undefined') return;
		const observer = new IntersectionObserver((entries) => {
			if (entries.some((e) => e.isIntersecting)) load();
		});
		observer.observe(element);
		return () => observer.disconnect();
	};
}
