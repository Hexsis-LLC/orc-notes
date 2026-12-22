// The machines of a shared workspace, for its views (sync-service FR-042):
// which machine another machine's session runs on, and whom it's shared with.
import type { MachineRef, Session } from '$lib/api';

/** What the views know of a workspace's machines, as the `workspace` command gives it. */
export type SharedDetail = {
	sessions: Session[];
	/** The machine that holds it, as whose the views show it. */
	machine?: MachineRef | null;
	shared_with?: MachineRef[] | null;
};

/**
 * `machine`'s name when it isn't `holder`, the machine whose workspace a view
 * shows, or null. A machine that left sync and joined again has a new ID and
 * its name, so either being the same makes it the same machine.
 */
export function elsewhere(
	machine: MachineRef | null | undefined,
	holder: MachineRef | null | undefined
): string | null {
	if (!machine || !holder) return null;
	return machine.id === holder.id || machine.name === holder.name ? null : machine.name;
}

/** Each session that runs on another machine than the workspace's own, with that machine's name. */
export function otherMachines(detail: SharedDetail | null | undefined): Record<string, string> {
	const others: Record<string, string> = {};
	for (const session of detail?.sessions ?? []) {
		const name = elsewhere(session.machine, detail?.machine);
		if (name) others[session.name] = name;
	}
	return others;
}

/** The other machine `session` runs on, by name, or null when it's the workspace's own. */
export function otherMachine(
	detail: SharedDetail | null | undefined,
	session: string
): string | null {
	return otherMachines(detail)[session] ?? null;
}

const list = new Intl.ListFormat('en', { type: 'conjunction' });

/** "Shared with Omarchy and Build box", or null when no other machine shares it. */
export function sharedWith(machines: MachineRef[] | null | undefined): string | null {
	if (!machines || machines.length === 0) return null;
	return `Shared with ${list.format(machines.map((machine) => machine.name))}`;
}
