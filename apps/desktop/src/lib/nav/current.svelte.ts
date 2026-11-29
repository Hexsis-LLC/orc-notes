import type { ReferenceTarget } from '$lib/api';

/**
 * What the current view names, so Copy link in the toolbar and Cmd+Shift+C
 * copy its reference (FR-016). Each screen sets it while it's shown.
 */
class CurrentView {
	target = $state.raw<ReferenceTarget | null>(null);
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
