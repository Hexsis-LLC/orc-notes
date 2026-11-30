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

/** Records the platform the backend reported. */
export function setPlatform(platform: Platform): void {
	current = platform;
}
