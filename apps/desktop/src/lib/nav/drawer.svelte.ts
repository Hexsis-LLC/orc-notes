// The sidebar as a drawer (desktop-layout-linux FR-004 to FR-007): below
// 720 px of window width the 240 px sidebar leaves the layout, and the
// toolbar's Menu button opens it over the main column. AppShell.svelte lays
// it out from the same breakpoint, in CSS; this keeps the behaviour: whether
// it's open, closing it when the window widens, and where focus goes.

/** The window widths at which the sidebar is a drawer. Keep equal to AppShell's. */
export const DRAWER_QUERY = '(max-width: 719.98px)';

class Drawer {
	/** Whether the window is narrow enough that the sidebar is a drawer. */
	narrow = $state(matches());
	/** Whether the drawer is open. Only ever true while narrow. */
	open = $state(false);

	/** Follows the window's width; returns the function that stops. */
	watch(): () => void {
		if (typeof window === 'undefined' || typeof window.matchMedia !== 'function') return () => {};
		const query = window.matchMedia(DRAWER_QUERY);
		const update = () => {
			this.narrow = query.matches;
			if (!query.matches) this.open = false;
		};
		update();
		query.addEventListener('change', update);
		return () => query.removeEventListener('change', update);
	}

	show(): void {
		if (this.narrow) this.open = true;
	}

	/**
	 * Closes the drawer. `refocus` gives the toolbar's Menu button focus, as
	 * Esc, the scrim, and the drawer's own Menu button do; following a link
	 * leaves focus to the page it opens.
	 */
	close(refocus = false): void {
		if (!this.open) return;
		this.open = false;
		if (refocus)
			queueMicrotask(() =>
				document.querySelector<HTMLElement>('[data-menu-button="toolbar"]')?.focus()
			);
	}
}

function matches(): boolean {
	return (
		typeof window !== 'undefined' &&
		typeof window.matchMedia === 'function' &&
		window.matchMedia(DRAWER_QUERY).matches
	);
}

export const drawer = new Drawer();
