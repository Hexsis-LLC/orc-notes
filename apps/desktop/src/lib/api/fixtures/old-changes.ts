// What can keep this machine's old changes on the sync service
// (prune-old-work FR-006), in the CLI's words: only when a layout test or a
// dev URL asks, with `?old-changes=behind` and the other names here.
import type { OldChanges, SyncMachine } from '$lib/api';

const box = { name: 'box', version: '0.8.0' };
const pc = { name: 'pc', version: '0.9.0' };
const vm = { name: 'vm', version: null };
const stay = 'Old changes stay on the service until';
const inItsWebUi = 'from the service in its web UI.';
const again_at = '2026-12-27T04:30:00.000Z';

export const oldChanges: Record<string, OldChanges> = {
	behind: {
		reason: 'machines',
		machines: [box],
		why: `${stay} box updates Orc Notes.`,
		way_out: `Update it to 0.10.0 or later, or, if it's gone, remove it ${inItsWebUi}`
	},
	several: {
		reason: 'machines',
		machines: [box, pc],
		why: `${stay} box and pc update Orc Notes.`,
		way_out: `Update each to 0.10.0 or later, or remove any that's gone ${inItsWebUi}`
	},
	never: {
		reason: 'machines',
		machines: [vm],
		why: `${stay} vm connects with Orc Notes 0.10.0 or later.`,
		way_out: `Connect it, or, if it's gone, remove it ${inItsWebUi}`
	},
	mixed: {
		reason: 'machines',
		machines: [box, vm],
		why: `${stay} box updates Orc Notes, and vm connects with Orc Notes 0.10.0 or later.`,
		way_out: `Update box to 0.10.0 or later and connect vm, or remove any that's gone ${inItsWebUi}`
	},
	service: {
		reason: 'service',
		why: `${stay} it's upgraded.`,
		way_out: 'Upgrade your sync service to 0.10.0 or later.'
	},
	refused: {
		reason: 'refused',
		code: 'REPLACED_MISMATCH',
		message: "The operations 7043 to 7058 aren't one full copy of that workspace.",
		again_at,
		why: "The sync service refused to drop old changes (REPLACED_MISMATCH: The operations 7043 to 7058 aren't one full copy of that workspace).",
		way_out: `Nothing is lost. This machine tries again with a new copy after ${again_at}.`
	}
};

/** The machines on the service in that state: this one and the MacBook Pro up to date, and those that aren't. */
export function machinesHolding(held: OldChanges): SyncMachine[] {
	const ready = [
		{ name: 'MacBook Pro', version: '0.10.0' },
		{ name: 'Omarchy', version: '0.10.0' }
	];
	const behind = held.reason === 'machines' ? held.machines : [];
	return [...ready, ...behind].map(({ name, version }, index) => ({
		id: name,
		name,
		slot: index + 1,
		version,
		status: version ? 'live' : 'never_connected',
		last_seen: null,
		this: name === 'Omarchy'
	}));
}
