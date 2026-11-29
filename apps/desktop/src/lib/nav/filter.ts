import type { Filter, Group } from '$lib/api';

/**
 * ADR 0003's filters in its order, each with its URL parameter name. A
 * workspace view's URL search parameters and its filtered-view reference
 * convert one to one (FR-009).
 */
const order = [
	['session', 'session'],
	['workflow', 'workflow'],
	['status', 'status'],
	['group', 'group'],
	['needs_human', 'needs-human'],
	['parent', 'parent'],
	['text', 'text'],
	['all', 'all'],
	['deleted', 'deleted']
] as const satisfies readonly (readonly [keyof Filter, string])[];

const flags = new Set<keyof Filter>(['needs_human', 'all', 'deleted']);
const groups: readonly Group[] = ['todo', 'in_progress', 'waiting', 'done'];

/** Reads a filter from URL search parameters, leaving out anything ADR 0003 doesn't name. */
export function filterFromParams(params: URLSearchParams): Filter {
	const filter: Filter = {};
	for (const [key, param] of order) {
		const value = params.get(param);
		if (value === null || value === '') continue;
		if (flags.has(key)) {
			if (value === 'true') (filter as Record<string, unknown>)[key] = true;
		} else if (key === 'group') {
			if ((groups as readonly string[]).includes(value)) filter.group = value as Group;
		} else {
			(filter as Record<string, unknown>)[key] = value;
		}
	}
	return filter;
}

/** Writes a filter as URL search parameters, in ADR 0003's order. */
export function filterToParams(filter: Filter): URLSearchParams {
	const params = new URLSearchParams();
	for (const [key, param] of order) {
		const value = filter[key];
		if (value === undefined || value === false || value === '') continue;
		params.set(param, value === true ? 'true' : String(value));
	}
	return params;
}

/** The search string for a filter, with its leading `?`, or empty. */
export function filterToSearch(filter: Filter): string {
	const params = filterToParams(filter).toString();
	return params ? `?${params}` : '';
}
