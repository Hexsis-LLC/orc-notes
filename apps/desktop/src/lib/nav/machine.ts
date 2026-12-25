/**
 * Another machine's workspace in the app's routes (sync-service FR-030).
 *
 * People see `/m/<machine-id>/w/<workspace>/…`. Inside, the `reroute` hook
 * maps that to `/w/<workspace>@<machine-id>/…`, so every workspace route and
 * view serves both, and a workspace parameter, its key, names the machine
 * too: a workspace's slug never holds an `@`. Views pass the key through;
 * the API splits it, and the route helper turns it back into what people
 * see.
 */

/** A workspace key: its name, and the machine whose read-only copy holds it. */
export type Keyed = { name: string; machine: string | null };

/** The key for a workspace on `machine`, or this machine's for none. */
export function workspaceKey(name: string, machine?: string | null): string {
	return machine ? `${name}@${machine}` : name;
}

/** A key's workspace name and machine. */
export function splitKey(key: string): Keyed {
	const at = key.indexOf('@');
	return at < 0
		? { name: key, machine: null }
		: { name: key.slice(0, at), machine: key.slice(at + 1) || null };
}

/** The name to show for a key. */
export function nameOf(key: string): string {
	return splitKey(key).name;
}

const VISIBLE = /^\/m\/([^/]+)\/w\/([^/]+)(\/.*)?$/;
const INTERNAL = /^\/w\/([^/]+?)(?:@|%40)([^/]+)(\/.*)?$/;

/** The route a visible path to another machine's workspace serves, or none. */
export function toInternal(path: string): string | undefined {
	const match = VISIBLE.exec(path);
	if (!match) return undefined;
	const [, machine, name, rest] = match;
	return `/w/${name}@${machine}${rest ?? ''}`;
}

/** The machine whose workspace a visible path opens, or null for this machine's. */
export function machineOf(path: string): string | null {
	return VISIBLE.exec(path)?.[1] ?? null;
}

/** What people see for a route: another machine's workspace under `/m/<id>`. */
export function toVisible(path: string): string {
	const match = INTERNAL.exec(path);
	if (!match) return path;
	const [, name, machine, rest] = match;
	return `/m/${machine}/w/${name}${rest ?? ''}`;
}

/**
 * The key of the workspace an item is in. An item of a shared workspace's
 * joined list names its own machine's (sync-service FR-064); any other is
 * in the workspace the list was read for, `key`. With its ID it makes the
 * one key that's an item's own, since machines repeat short IDs.
 */
export function itemKey(
	key: string,
	item: { workspace?: string; read_only?: boolean; machine?: { id: string } | null }
): string {
	const { workspace, read_only, machine } = item;
	return workspace === undefined ? key : keyFor({ workspace, read_only, machine });
}

/**
 * How a shared workspace's views tell an item from another machine's with the
 * same short ID: its ID alone in the open workspace, `key`, and its
 * workspace's key and its ID in another machine's.
 */
export function localId(key: string, item: Parameters<typeof itemKey>[1], id: string): string {
	const its = itemKey(key, item);
	return its === key ? id : `${its}/${id}`;
}

/**
 * What a label that names an item by its short ID adds for another
 * machine's, since machines repeat short IDs: " on Omarchy", or nothing.
 */
export function onMachine(item: {
	read_only?: boolean;
	machine?: { name: string } | null;
}): string {
	return item.read_only ? ` on ${item.machine?.name ?? 'another machine'}` : '';
}

/** A card's or group's key: another machine's names its machine. */
export function keyFor(item: {
	name?: string;
	workspace?: string;
	read_only?: boolean;
	machine?: { id: string } | null;
}): string {
	const name = item.name ?? item.workspace ?? '';
	return workspaceKey(name, item.read_only ? (item.machine?.id ?? null) : null);
}
