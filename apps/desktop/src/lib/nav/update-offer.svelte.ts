// The update the sidebar offers above Settings: the newer release the last
// check recorded, read from `update_status` and kept current as checks and
// installs start and end in any window. It reads only what a check already
// recorded, and never asks for a release itself.
import {
	api,
	live,
	onUpdateCheckFinished,
	onUpdateFinished,
	onUpdateSettingsChanged,
	type UpdateStatus
} from '$lib/api';

/**
 * The newer release to offer, or null: none while nothing is recorded, this
 * version is the newest, updates can't run here (Linux, where the app has no
 * updater and nothing checks), update checks are off, or the update is
 * installed, or on Windows downloaded, and waits for a restart.
 */
export function offeredUpdate(status: UpdateStatus | undefined): string | null {
	if (!status || status.reason !== null) return null;
	if (status.install.state === 'installed' || status.install.state === 'downloaded') return null;
	return status.availability.state === 'newer' ? status.availability.version : null;
}

/** Creates the sidebar's offer in a component or an effect root. */
export function updateOffer(): { readonly version: string | null } {
	const status = live(() => api.updateStatus());

	$effect(() => {
		const reload = () => void status.refetch();
		// A check that recorded a release, an install that ended, and update
		// checks switched in Settings or with `orcnotes update checks`.
		const stops = [
			onUpdateCheckFinished(reload),
			onUpdateFinished(reload),
			onUpdateSettingsChanged(reload)
		].map((pending) => pending.catch(() => null));
		// Stopping fails only when the IPC behind it is already gone.
		return () => {
			for (const stop of stops) void stop.then((unlisten) => unlisten?.()).catch(() => {});
		};
	});

	return {
		get version() {
			return offeredUpdate(status.value);
		}
	};
}
