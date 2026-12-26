import { exactTime } from '$lib/format/time';

/** One line of a unified diff, without its headers. */
export type DiffLine = { kind: 'same' | 'added' | 'removed'; text: string };

/** Reads the core's unified line diff (similar's format) into lines. */
export function diffLines(unified: string | null): DiffLine[] {
	if (!unified) return [];
	return unified
		.replace(/\n$/, '')
		.split('\n')
		.filter((line) => !line.startsWith('---') && !line.startsWith('+++') && !line.startsWith('@@'))
		.filter((line) => !line.startsWith('\\'))
		.map((line) => {
			if (line.startsWith('+')) return { kind: 'added', text: line.slice(1) };
			if (line.startsWith('-')) return { kind: 'removed', text: line.slice(1) };
			return { kind: 'same', text: line.slice(1) };
		});
}

const fieldNames: Record<string, string> = {
	status_group: 'status group',
	needs_human: 'needs you',
	human_note: 'human note',
	blocked_by: 'blocked by',
	related_to: 'related to',
	created: 'created',
	next_step_confirmed: 'next step confirmed'
};

/** A changed field's name as people read it. */
export function fieldName(field: string): string {
	return fieldNames[field] ?? field.replace(/_/g, ' ');
}

const groupWords: Record<string, string> = {
	todo: 'to do',
	in_progress: 'in progress',
	waiting: 'waiting',
	done: 'done'
};

/** The fields whose value is a time, stored in UTC. */
const timeFields = new Set(['revisit_at', 'deadline_at']);

/** A checklist item, as the core gives it in a version. */
type ChecklistItem = { text: string; state: 'open' | 'ticked' | 'waived' };

/**
 * A field's value as people read it; a status group reads as words, a time
 * as the exact time in the person's time zone, and a checklist as each
 * item's text and whether it's open, ticked, or waived.
 */
export function fieldValue(value: unknown, field?: string): string {
	if (field === 'status_group' && typeof value === 'string') return groupWords[value] ?? value;
	const isTime = typeof value === 'string' && !Number.isNaN(Date.parse(value));
	if (field && timeFields.has(field) && isTime) return exactTime(value);
	if (value === null || value === undefined || value === '') return 'none';
	if (typeof value === 'boolean') return value ? 'yes' : 'no';
	if (field === 'checklist' && Array.isArray(value) && value.length)
		return (value as ChecklistItem[]).map((item) => `${item.text} (${item.state})`).join(', ');
	if (Array.isArray(value)) return value.length ? value.join(', ') : 'none';
	return String(value);
}
