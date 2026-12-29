import { withoutComments } from '$lib/markdown/parse';

/** The section that holds a structured human note's ask. */
const ASK = /^\s{0,3}##\s+What I need from you\s*#*\s*$/;

/**
 * A human note's lead, as plain text, for a one-line preview under an
 * entry's title: its ask. In a note with the six sections, that's the first
 * line of text under `## What I need from you`; in any other note, it's the
 * first non-empty line. HTML comments, such as the guidance in the note's
 * template, are left out.
 */
export function leadOf(note: string | null): string | null {
	if (!note) return null;
	const lines = withoutComments(note).split('\n');
	const ask = lines.findIndex((line) => ASK.test(line));
	const under =
		ask === -1
			? undefined
			: lines.slice(ask + 1).find((line) => line.trim() !== '' && !/^\s{0,3}#{1,6}\s/.test(line));
	const first = under ?? lines.find((line) => line.trim() !== '');
	if (!first) return null;
	return plain(first);
}

/** A line of Markdown as plain text, without its block or inline markers. */
function plain(line: string): string {
	return line
		.replace(/^\s*(#{1,6}\s+|[-*+]\s+|\d+[.)]\s+|>\s*)/, '')
		.replace(/(\*\*|__|\*|_|`)/g, '')
		.replace(/\[([^\]]*)\]\([^)]*\)/g, '$1')
		.trim();
}
