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
