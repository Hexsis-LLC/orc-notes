/**
 * A human note's lead: its first non-empty line as plain text, for a one-line
 * preview under an entry's title. A note's first line is its ask.
 */
export function leadOf(note: string | null): string | null {
	if (!note) return null;
	const first = note.split('\n').find((line) => line.trim() !== '');
	if (!first) return null;
	return first
		.replace(/^\s*(#{1,6}\s+|[-*+]\s+|\d+[.)]\s+|>\s*)/, '')
		.replace(/(\*\*|__|\*|_|`)/g, '')
		.replace(/\[([^\]]*)\]\([^)]*\)/g, '$1')
		.trim();
}
