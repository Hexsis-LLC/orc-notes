// Places: the cards, rows, and items that open an entry, and the way back to
// them (FR-033, FR-034, FR-035). Every place that opens an entry carries
// `data-place="<workspace>/<entry>"` and `data-place-label="<id>, <title>"`;
// the map card, the list row, and the Waiting on you item for one entry share
// that key. Opening one records where it was opened from; going back there
// finds the same place, brings it into view, gives it focus, highlights it
// for a moment, and announces it.

import { announce } from './announce.svelte';

/** How long a place stays highlighted after you come back to it. */
export const HIGHLIGHT_FOR = 1500;
/** How long a place may take to appear after a page opens, such as a map reading its cards. */
export const WAIT_FOR_PLACE = 1500;

/** An entry's place key, the same on the map, in the list, and in Waiting on you. */
export function placeKey(workspace: string, entry: string): string {
	return `${workspace}/${entry}`;
}

/**
 * A place's element on the current page, if it's there: in the live screen,
 * never in a frozen copy of the page left behind.
 */
export function findPlace(
	key: string,
	root: ParentNode = document.querySelector('[data-screen]') ?? document
): HTMLElement | null {
	return root.querySelector<HTMLElement>(`[data-place="${CSS.escape(key)}"]`);
}

/** A page's address as the trail compares it: its path and search. */
export function addressOf(url: URL | Location): string {
	return `${url.pathname}${url.search}`;
}

type Step = { address: string; key: string; label: string };

/**
 * The trail of places opened, newest last: each records the page it was
 * opened from and the place on it. Going back to one of those pages returns
 * to its place.
 */
export class Trail {
	#steps: Step[] = [];
	/** The most steps kept; older ones are forgotten. */
	static readonly LIMIT = 50;

	/** Records that `key` on the page at `address` was opened. */
	left(address: string, key: string, label: string): void {
		this.#steps.push({ address, key, label });
		if (this.#steps.length > Trail.LIMIT) this.#steps.shift();
	}

	/**
	 * The place to return to on arriving back at `address`, if a step was
	 * opened from there; it and every step after it are spent.
	 */
	returnTo(address: string): { key: string; label: string } | null {
		for (let i = this.#steps.length - 1; i >= 0; i -= 1) {
			if (this.#steps[i].address !== address) continue;
			const { key, label } = this.#steps[i];
			this.#steps.length = i;
			return { key, label };
		}
		return null;
	}

	/** The newest step, without spending it. */
	peek(): Step | null {
		return this.#steps.at(-1) ?? null;
	}

	clear(): void {
		this.#steps.length = 0;
	}
}

/** The app's one trail. */
export const trail = new Trail();

/**
 * Resolves with the element `find` returns once it's there, or null after
 * `within` ms, or sooner once `settledWithout` says the page has finished
 * loading and the element still isn't there.
 */
export function whenPresent<T>(
	find: () => T | null,
	within = WAIT_FOR_PLACE,
	settledWithout: () => boolean = () => false
): Promise<T | null> {
	const found = find();
	if (found) return Promise.resolve(found);
	return new Promise((resolve) => {
		const start = Date.now();
		// The page has drawn its data twice in a row without the place: it's gone.
		let idle = 0;
		const timer = setInterval(() => {
			const now = find();
			idle = !now && settledWithout() ? idle + 1 : 0;
			if (now || idle >= 2 || Date.now() - start >= within) {
				clearInterval(timer);
				resolve(now ?? null);
			}
		}, 16);
	});
}

const highlights = new WeakMap<HTMLElement, ReturnType<typeof setTimeout>>();

/**
 * Highlights a place for a moment with `data-returned`. The styles fade it
 * out; with reduced motion it shows still and goes when the time is up, so
 * the highlight never depends on motion.
 */
export function highlight(element: HTMLElement, duration = HIGHLIGHT_FOR): void {
	clearTimeout(highlights.get(element));
	element.removeAttribute('data-returned');
	// Re-adding the attribute restarts the fade when you come back twice.
	void element.offsetWidth;
	element.setAttribute('data-returned', '');
	element.style.setProperty('--returned-for', `${duration}ms`);
	highlights.set(
		element,
		setTimeout(() => {
			element.removeAttribute('data-returned');
			highlights.delete(element);
		}, duration)
	);
}

/**
 * The control that opens a place: its link marked `data-opener`, or else its
 * first link, or the place itself.
 */
export function opener(place: HTMLElement): HTMLElement {
	if (place.matches('a[href]')) return place;
	return (
		place.querySelector<HTMLElement>('[data-opener]') ??
		place.querySelector<HTMLElement>('a[href]') ??
		place
	);
}

/**
 * Arrives at a place: gives its link focus, which brings it into view (a map
 * card centres itself), highlights it, and announces it.
 */
export function arriveAt(place: HTMLElement, message: string): void {
	opener(place).focus();
	highlight(place);
	announce(message);
}
