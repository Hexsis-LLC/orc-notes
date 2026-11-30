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

describe('Given a human note without a "What I need from you" section', () => {
	it('When its lead is read, then it is the first line with text', () => {
		expect(leadOf('## What this is\n\nThree looks.')).toBe('What this is');
	});
});
