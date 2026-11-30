import type { ReferenceTarget } from '$lib/api';

/**
 * What the current view names, so Copy link in the toolbar and Cmd+Shift+C
 * copy its reference (FR-016). Each screen sets it while it's shown.
 */
export type Crumb = {
	label: string;
	href?: string;
	/** The entry's ID, shown before its title, when the crumb is an entry. */
	id?: string;
	/**
	 * The place the crumb's page shows the way you came, highlighted when you
	 * go up to it (FR-038): the card, row, or item of the level below.
	 */
	place?: { key: string; label: string };
	/** How many entries inside it, at any depth, wait on you (FR-040). */
	waiting?: number;
};

/** A breadcrumb as words, for the back and forward tooltips: "e4 · Desktop app track". */
export function describeCrumbs(crumbs: Crumb[]): string {
	const last = crumbs.at(-1);
	if (!last) return '';
	if (last.id) return `${last.id} · ${last.label}`;
	return crumbs.length > 1 ? `${crumbs[0].label} · ${last.label}` : last.label;
}

class CurrentView {
	target = $state.raw<ReferenceTarget | null>(null);
	/** The breadcrumb, from the outermost place to the current screen. */
	crumbs = $state.raw<Crumb[]>([]);
}

export const currentView = new CurrentView();

/** Sets the current view's target while the calling component is mounted. */
export function setCurrentTarget(target: () => ReferenceTarget | null): void {
	$effect(() => {
		currentView.target = target();
		return () => {
			currentView.target = null;
		};
	});
}

/**
 * Sets the breadcrumb while the calling component is mounted. Returning null
 * leaves the breadcrumb to another screen, such as a page inside a layout.
 */
export function setCrumbs(crumbs: () => Crumb[] | null): void {
	$effect(() => {
		const next = crumbs();
		if (next === null) return;
		currentView.crumbs = next;
		return () => {
			currentView.crumbs = [];
		};
	});
}
