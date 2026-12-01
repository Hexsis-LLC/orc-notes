// What the layout suite found broken before the track fixed it, by view and
// platform, with the phase that fixes it (desktop-layout-linux T1.3). Each
// phase removes its own lines; the suite fails on a line whose view now
// passes, so none is left behind. Phase 7 leaves this list empty.
import type { Platform } from './open';

// Every view also scrolls the page by 1 px at every width (FR-018), which the
// shell's phase fixes with the rest of the shell.
const broken: Record<string, string> = {
	'the workspace cards': 'P3',
	'Waiting on you': 'P3',
	'the Instructions screen': 'P3',
	'Add a project': 'P3',
	Settings: 'P4',
	'the list': 'P3',
	Kanban: 'P3',
	'the map': 'P3',
	"an entry's map": 'P3',
	"a session's map": 'P3',
	'the activity feed': 'P3',
	"a workspace's Instructions tab": 'P3',
	"a session's Log tab": 'P3',
	'an entry': 'P3',
	"an entry's human note": 'P3',
	'a past version': 'P3',
	'a comparison': 'P3',
	'the missing database screen': 'P2',
	'the older database screen': 'P2',
	'the newer database screen': 'P2'
};

/** The phase that fixes this view on this platform, or null when it passes. */
export function knownBroken(view: string, platform: Platform): string | null {
	return broken[`${view} on ${platform}`] ?? broken[view] ?? null;
}
