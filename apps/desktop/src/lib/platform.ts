// The platform the app runs on, read once from the backend before the first
// page renders (+layout.ts), never from the user agent. It picks the
// shortcuts and how they read: ⌘ on macOS, Ctrl on Linux
// (release-arch-linux FR-008).
import type { Platform } from '$lib/api/types';

let current: Platform = 'macos';

/** The platform the app runs on: macOS until the backend says otherwise. */
export function currentPlatform(): Platform {
	return current;
}

/**
 * Records the platform the backend reported, and marks it on the root
 * element (`<html data-platform>`), so styles follow it too: macOS keeps
 * the sidebar's band for the traffic lights (desktop-layout-linux FR-002).
 */
export function setPlatform(platform: Platform): void {
	current = platform;
	document.documentElement.dataset.platform = platform;
}
