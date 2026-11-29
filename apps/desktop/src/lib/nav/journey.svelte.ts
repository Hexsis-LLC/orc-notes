// Getting around and back (FR-033, FR-034, FR-035): opening a place grows the
// page out of it, going back shrinks the page into it and highlights it, and
// Back (⌘[, the toolbar's back control, or Esc on an entry) goes back. The
// root layout wires these to SvelteKit's navigation hooks.

import type { AfterNavigate, OnNavigate } from '@sveltejs/kit';
import { goto } from '$app/navigation';
import { announce } from './announce.svelte';
import { shortcutFor } from './shortcuts';
import { freeze, grow, settled, shrink, thaw, type Frozen } from './morph';
import { addressOf, findPlace, highlight, opener, trail, whenPresent, type Trail } from './places';

/** SvelteKit's index of the current history entry. */
function historyIndex(): number | null {
	const index = (history.state as Record<string, unknown> | null)?.['sveltekit:history'];
	return typeof index === 'number' ? index : null;
}

class Journey {
	/** How many pages back the app can go. */
	depth = $state(0);
	/** Whether there's a page to go forward to, after going back. */
	canForward = $state(false);
	#start: number | null = null;
	/** The furthest history index reached since the app started. */
	#furthest: number | null = null;
	/** The index of the page before this one. */
	#last: number | null = null;
	#returning: { key: string; label: string; frozen: Frozen | null } | null = null;

	readonly steps: Trail;

	constructor(steps: Trail) {
		this.steps = steps;
	}

	/** Back one page, when there's one to go back to in the app. */
	back(): void {
		if (this.depth > 0) history.back();
	}

	forward(): void {
		if (this.canForward) history.forward();
	}

	/**
	 * Takes the back keys: ⌘[ and ⌘] go back and forward, and Esc goes back
	 * from an entry's page. Returns whether it took the key.
	 */
	keydown(event: KeyboardEvent, { onEntry }: { onEntry: boolean }): boolean {
		if (event.defaultPrevented || typing(event.target)) return false;
		const shortcut = shortcutFor(event);
		const plain = !event.metaKey && !event.ctrlKey && !event.altKey && !event.shiftKey;
		// Esc closes whatever is open, such as the sessions menu, before it goes back.
		const closes = document.querySelector('[aria-expanded="true"]') !== null;
		if (shortcut === 'back' || (event.key === 'Escape' && plain && onEntry && !closes)) {
			event.preventDefault();
			this.back();
			return true;
		}
		if (shortcut === 'forward') {
			event.preventDefault();
			this.forward();
			return true;
		}
		return false;
	}

	/**
	 * Follows a click on a place's link, or on a Show on map link, so the
	 * page grows out of the place or shrinks into it. Other clicks go on as
	 * usual.
	 */
	follow = (event: MouseEvent): void => {
		if (event.defaultPrevented || event.button !== 0) return;
		if (event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return;
		const link = (event.target as Element | null)?.closest?.<HTMLAnchorElement>('a[href]');
		if (!link || link.target || link.hasAttribute('download')) return;
		if (new URL(link.href, location.href).origin !== location.origin) return;
		const shows = link.dataset.showPlace;
		const place = link.closest<HTMLElement>('[data-place]');
		if (!shows && !place) return;
		event.preventDefault();
		if (shows) void this.show(link, shows);
		else if (place) void this.open(place, link);
	};

	/**
	 * Opens what a place's link leads to, through any pages it names in
	 * `data-via` first, so Back returns through each of them to the place.
	 */
	async open(place: HTMLElement, link: HTMLAnchorElement): Promise<void> {
		const key = place.dataset.place ?? '';
		const label = place.dataset.placeLabel ?? key;
		const from = place.getBoundingClientRect();
		const frozen = freeze();
		const stops = [...(link.dataset.via ? [link.dataset.via] : []), link.getAttribute('href')!];
		try {
			for (const stop of stops) {
				this.steps.left(addressOf(location), key, label);
				// Every stop is a resolved route from the page that rendered the link.
				// eslint-disable-next-line svelte/no-navigation-without-resolve
				await goto(stop);
			}
		} catch (error) {
			thaw(frozen);
			throw error;
		}
		await settled();
		await grow(frozen, from);
	}

	/** Shows an entry's place on the map from anywhere, highlighted. */
	async show(link: HTMLAnchorElement, key: string): Promise<void> {
		const label = link.dataset.placeLabel ?? key;
		const frozen = freeze();
		// The link's href is a resolved map route.
		// eslint-disable-next-line svelte/no-navigation-without-resolve
		await goto(link.getAttribute('href')!);
		await this.#land(key, `${label}, on the map`, frozen);
	}

	/** Before a page changes: going back to a page a place was opened from freezes this one. */
	navigating = (navigation: Pick<OnNavigate, 'type' | 'to'>): void => {
		if (navigation.type !== 'popstate' || !navigation.to) return;
		const back = this.steps.returnTo(addressOf(navigation.to.url));
		if (back) this.#returning = { ...back, frozen: freeze() };
	};

	/** After a page changes: a return lands on its place. */
	arrived = (navigation: Pick<AfterNavigate, 'type'>): void => {
		const index = historyIndex();
		if (navigation.type === 'enter' || this.#start === null) {
			this.#start = index;
			this.#furthest = index;
		} else if (index !== null && navigation.type !== 'popstate') {
			// A new page drops every page ahead of it; one that replaces this
			// page, such as a filter's, keeps them.
			if (this.#last === null || index > this.#last) this.#furthest = index;
		} else if (index !== null && this.#furthest !== null) {
			this.#furthest = Math.max(this.#furthest, index);
		}
		this.#last = index;
		this.depth = index !== null && this.#start !== null ? Math.max(0, index - this.#start) : 0;
		this.canForward = index !== null && this.#furthest !== null && index < this.#furthest;
		const returning = this.#returning;
		this.#returning = null;
		if (returning) void this.#land(returning.key, `Back to ${returning.label}`, returning.frozen);
	};

	/**
	 * Lands on a place once the page shows it: gives it focus, which brings
	 * it into view, shrinks the page left behind into it, then highlights it
	 * and announces it.
	 */
	async #land(key: string, message: string, frozen: Frozen | null): Promise<void> {
		const place = await whenPresent(() => findPlace(key));
		if (place) {
			opener(place).focus();
			await settled();
		}
		await shrink(frozen, place);
		if (place) highlight(place);
		announce(message);
	}
}

/** The app's one journey. */
export const journey = new Journey(trail);

/** Whether a key press is typing into a field, which no shortcut takes. */
export function typing(target: EventTarget | null): boolean {
	return (
		target instanceof HTMLElement &&
		(target.isContentEditable || target.closest('input, textarea, select') !== null)
	);
}
