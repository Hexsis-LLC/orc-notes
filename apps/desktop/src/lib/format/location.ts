/**
 * How a workspace's location reads wherever the app shows one
 * (workspace-locations FR-001): its repository's folder, or the folder it was
 * made in outside any repository, or, before either is recorded, a line that
 * says so. The Workspaces page and Settings › Workspaces share it.
 */
import type { Location } from '$lib/api';

/** The words a screen reader hears before the path. */
export function locationKind(location: Location): string {
	return location.kind === 'repository' ? 'Repository at' : 'Folder at';
}

/** What shows when no location is recorded yet. */
export const NO_LOCATION = 'Folder not recorded yet';

/** Why none is, as a tooltip. */
export const NO_LOCATION_WHY = 'Recorded the next time an agent starts or resumes a session in it.';
