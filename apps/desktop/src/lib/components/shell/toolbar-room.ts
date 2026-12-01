// The room the toolbar's controls have (desktop-layout-linux FR-009). The
// toolbar measures its own content width and shares it, so a control can
// give up its shortcut hint, then its label, to the eye while keeping them in
// its name, through the one `.visually-hidden` helper in base.css: a container
// query can't apply a class. Outside a toolbar there's no room to share, and
// a control shows everything.
import { getContext, setContext } from 'svelte';

const key = Symbol('toolbar-room');

/** Below this width the toolbar's controls hide their shortcut hints. */
export const HINTS_FROM = 600;
/** Below this width Copy link shows its icon alone. */
export const LABELS_FROM = 480;

export type ToolbarRoom = { readonly width: number };

/** Shares the toolbar's width with the controls inside it. */
export function shareToolbarRoom(room: ToolbarRoom): void {
	setContext(key, room);
}

/** The toolbar's width, or Infinity outside a toolbar. */
export function toolbarWidth(): () => number {
	const room = getContext<ToolbarRoom | undefined>(key);
	return () => room?.width ?? Infinity;
}
