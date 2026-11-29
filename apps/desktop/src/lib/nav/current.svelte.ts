import type { ReferenceTarget } from '$lib/api';

/**
 * What the current view names, so Copy link in the toolbar and Cmd+Shift+C
 * copy its reference (FR-016). Each screen sets it while it's shown.
 */
export type Crumb = { label: string; href?: string };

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

/** Sets the breadcrumb while the calling component is mounted. */
export function setCrumbs(crumbs: () => Crumb[]): void {
	$effect(() => {
		currentView.crumbs = crumbs();
		return () => {
			currentView.crumbs = [];
		};
	});
}
