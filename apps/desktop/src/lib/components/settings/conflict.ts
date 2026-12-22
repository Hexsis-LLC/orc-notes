// A sync conflict in the app's words, for Settings › Sync (sync-service
// FR-042): what happened, and who settles it. The refusal itself, written
// for agents, shows under Details.
import type { SyncConflict } from '$lib/api';

/** What the refused operation did, from its kind: `entry.status` changes an entry. */
function what(kind: string): string {
	const [on, did] = kind.split('.');
	if (on === 'entry') return did === 'add' ? 'a new entry' : 'a change to an entry';
	if (on === 'fog') return did === 'add' ? 'a new fog item' : 'a change to a fog item';
	if (on === 'log') return 'a line in the session log';
	if (on === 'workflow') return 'a change to a workflow';
	if (on === 'instructions') return 'a change to an instruction';
	if (on === 'session') return 'a change to the session';
	return 'a change';
}

const capital = (text: string) => text.charAt(0).toUpperCase() + text.slice(1);

/** What happened, in a sentence or two. */
export function happened(conflict: SyncConflict): string {
	const change = what(conflict.kind);
	switch (conflict.code) {
		case 'SESSION_EXISTS':
			if (conflict.kind !== 'session.start') break;
			return "Another machine's session already has this name, so this one couldn't start in the shared workspace.";
		case 'SESSION_ON_OTHER_MACHINE':
			return `This session had moved to another machine before ${change} reached the sync service.`;
		case 'WORKSPACE_SHARED_FIRST':
			return `Another machine had already shared this workspace when ${conflict.machine} came back to sync, so what only ${conflict.machine} had is set aside.`;
		case 'WORKFLOW_NOT_FOUND':
			return `${capital(change)} is set aside. It uses a workflow this workspace no longer has.`;
		case 'STATUS_NOT_FOUND':
			return `${capital(change)} is set aside. It uses a status its workflow no longer has.`;
	}
	return `${capital(change)} is set aside. It clashed with a change another machine made first.`;
}

/** Who settles it and how, or why nobody needs to. */
export function settledBy(conflict: SyncConflict): string {
	if (conflict.earlier_service)
		return 'Nothing needs doing: it comes from a sync service this machine has left.';
	if (conflict.earlier_identity)
		return 'Nothing needs doing: it comes from before this machine joined sync again.';
	const agent = conflict.session ? "This session's agent" : 'An agent';
	const settles = `${agent} settles it${conflict.here ? '' : ` on ${conflict.machine}`}`;
	if (!conflict.drop_only) return `${settles}.`;
	return `${settles} by dropping it, as it can't be made again as it was.`;
}
