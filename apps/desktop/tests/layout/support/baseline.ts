// What the layout suite found broken before the track fixed it, by view and
// platform, with the phase that fixes it (desktop-layout-linux T1.3). Each
// phase removes its own lines; the suite fails on a line whose view now
// passes, so none is left behind. Phase 7 leaves this list empty.
import type { Platform } from './open';

const broken: Record<string, string> = {
	'an entry': 'P3',
	"an entry's human note": 'P3'
};

/** The phase that fixes this view on this platform, or null when it passes. */
export function knownBroken(view: string, platform: Platform): string | null {
	return broken[`${view} on ${platform}`] ?? broken[view] ?? null;
}
