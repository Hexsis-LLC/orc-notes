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
	created: 'created'
};

/** A changed field's name as people read it. */
export function fieldName(field: string): string {
	return fieldNames[field] ?? field.replace(/_/g, ' ');
}

/** A field's value as people read it. */
export function fieldValue(value: unknown): string {
	if (value === null || value === undefined || value === '') return 'none';
	if (typeof value === 'boolean') return value ? 'yes' : 'no';
	if (Array.isArray(value)) return value.length ? value.join(', ') : 'none';
	return String(value);
}
