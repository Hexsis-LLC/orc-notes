import type { EntrySummary, Group } from '$lib/api';
import type { GlyphState } from '../StatusGlyph.svelte';

/** The glyph for an entry in a list: needing you first, then its status group. */
export function glyphFor(entry: Pick<EntrySummary, 'needs_human' | 'status_group'>): GlyphState {
	if (entry.needs_human) return 'you';
	return entry.status_group;
}

export const groupLabels: Record<Group, string> = {
	todo: 'To do',
	in_progress: 'In progress',
	waiting: 'Waiting',
	done: 'Done'
};

/** FR-005's order of status groups. */
export const groupOrder: Group[] = ['todo', 'in_progress', 'waiting', 'done'];
