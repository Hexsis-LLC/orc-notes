import { api } from '$lib/api';
import type { Link } from './lineage';
import { itemKey } from './machine';

/**
 * The entries of `workspace` by ID, for the lineage of a list or Kanban view
 * filtered to the children of `parent` (FR-041), which runs up from it; none
 * without a parent, which reads nothing.
 */
export async function lineageLinks(
	workspace: string,
	parent: string | undefined
): Promise<Record<string, Link>> {
	if (!parent) return {};
	const { entries } = await api.entries(workspace, { all: true });
	return Object.fromEntries(
		entries.filter((e) => itemKey(workspace, e) === workspace).map((e) => [e.id, e])
	);
}
