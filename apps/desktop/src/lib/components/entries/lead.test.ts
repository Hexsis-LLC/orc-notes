import { describe, expect, it } from 'vitest';
import { leadOf } from './lead';

describe('Given a human note', () => {
	it('When its first line is plain, then the lead is that line', () => {
		expect(leadOf('Pick one design.\n\nMore detail.')).toBe('Pick one design.');
	});

	it('When its first line is a Markdown heading with emphasis, then the lead is plain text', () => {
		expect(leadOf('## Pick **one** [design](https://x)')).toBe('Pick one design');
	});

	it('When it starts with blank lines, then the lead is the first line with text', () => {
		expect(leadOf('\n\n- Decide now')).toBe('Decide now');
	});

	it('When there is no note, then there is no lead', () => {
		expect(leadOf(null)).toBeNull();
	});
});

describe('Given a human note with the six sections', () => {
	const note = [
		'## What this is',
		'',
		'Three looks for the same screens.',
		'',
		'## What I need from you',
		'',
		'Pick **one** of the [three designs](https://x).',
		'',
		'More about the pick.',
		'',
		'## Why it needs you',
		'',
		'The look is yours.'
	].join('\n');

	it('When its lead is read, then it is the first line under "What I need from you", as plain text', () => {
		expect(leadOf(note)).toBe('Pick one of the three designs.');
	});
});

// A person sees no comment, so none is the ask (review round 1 of #425, B-M1).
describe('Given a human note whose ask has HTML comments', () => {
	const leadUnder = (ask: string) =>
		leadOf(`## What this is\n\nA look.\n\n## What I need from you\n\n${ask}\n\n## Options\n\nOne.`);

	it.each([
		['the text is under a comment', '<!-- The ask. -->\n\nPick one.'],
		['the comment spans several lines', '<!-- The ask,\n\nin full. -->\n\nPick one.'],
		['the text follows a comment on its line', '<!-- The ask. --> Pick one.'],
		['the text follows a longer comment on its last line', '<!-- The\nask. --> Pick one.'],
		['two comments come first', '<!-- One. --><!-- Two. -->Pick one.'],
		['the comment is inside the text', 'Pick<!-- The ask. --> one.'],
		['the comment holds nothing', '<!--> Pick one.']
	])('When %s, then the lead is the text', (_, ask) => {
		expect(leadUnder(ask)).toBe('Pick one.');
	});

	it.each([
		['a code span', 'Is `<!-- kept -->` right?', 'Is <!-- kept --> right?'],
		['a code block', '    <!-- kept -->', '<!-- kept -->']
	])('When %s holds a comment, then the lead keeps it', (_, ask, lead) => {
		expect(leadUnder(ask)).toBe(lead);
	});

	it('When a comment before the ask holds its heading, then the lead is still the ask', () => {
		const note =
			'<!--\n## What I need from you\nThe ask.\n-->\n\n## What I need from you\n\nPick one.';
		expect(leadOf(note)).toBe('Pick one.');
	});
});

describe('Given a human note without a "What I need from you" section', () => {
	it('When its lead is read, then it is the first line with text', () => {
		expect(leadOf('## What this is\n\nThree looks.')).toBe('What this is');
	});
});
