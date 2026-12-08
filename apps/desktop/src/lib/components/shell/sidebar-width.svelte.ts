// How wide the sidebar shows beside the main column: the width the person
// chose, unless the window is too narrow to give the main column its room.
import { createSubscriber } from 'svelte/reactivity';
import { SIDEBAR_WIDTH, sidebarWidth } from '$lib/prefs/preferences.svelte';

// The window's width, read reactively. Not `svelte/reactivity/window`, whose
// module reads `matchMedia` as it loads, which the tests' jsdom lacks.
const followResize = createSubscriber((update) => {
	window.addEventListener('resize', update);
	return () => window.removeEventListener('resize', update);
});

function windowWidth(): number | undefined {
	if (typeof window === 'undefined') return undefined;
	followResize();
	return window.innerWidth;
}

/**
 * The room the main column always keeps beside the sidebar: what it has at
 * the 720 px breakpoint with the default sidebar, so a wider sidebar never
 * squeezes a view narrower than the narrowest it had there before.
 */
export const MAIN_MIN = 480;

/** The widest the sidebar can be in the window now. */
export function sidebarMax(): number {
	const width = windowWidth();
	if (width === undefined) return SIDEBAR_WIDTH.max;
	return Math.max(SIDEBAR_WIDTH.min, Math.min(SIDEBAR_WIDTH.max, width - MAIN_MIN));
}

/**
 * The sidebar's width now. A narrower window shows it narrower without
 * forgetting the chosen width, which comes back when the window widens.
 */
export function shownSidebarWidth(): number {
	return Math.min(sidebarWidth.width, sidebarMax());
}
