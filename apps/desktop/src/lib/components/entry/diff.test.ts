import { describe, expect, it } from 'vitest';
import { diffLines, fieldName, fieldValue } from './diff';

describe("Given the core's unified diff of a body", () => {
	const unified =
		'--- version 1\n+++ version 3\n@@ -1,2 +1,2 @@\n Keep this.\n-Old line.\n+New line.\n';

	it('When it is read, then the headers are dropped and each line keeps its kind', () => {
		expect(diffLines(unified)).toEqual([
			{ kind: 'same', text: 'Keep this.' },
			{ kind: 'removed', text: 'Old line.' },
			{ kind: 'added', text: 'New line.' }
		]);
	});

	it('When there is no diff, then there are no lines', () => {
		expect(diffLines(null)).toEqual([]);
	});
});

describe('Given changed fields', () => {
	it('When the field is needs_human, then it reads as needs you', () => {
		expect(fieldName('needs_human')).toBe('needs you');
	});

	it('When the field is next_step_confirmed, then it reads as next step confirmed', () => {
		expect(fieldName('next_step_confirmed')).toBe('next step confirmed');
	});

	it('When a value is true, then it reads as yes', () => {
		expect(fieldValue(true)).toBe('yes');
	});

	it('When a value is an empty list, then it reads as none', () => {
		expect(fieldValue([])).toBe('none');
	});

	it('When a status group changes, then it reads as words', () => {
		expect(fieldValue('in_progress', 'status_group')).toBe('in progress');
	});
});

// The test run pins its time zone to Asia/Kolkata, UTC+5:30 (vite.config.ts).
describe('Given a changed revisit time, stored in UTC', () => {
	it('When it is read as a value, then it reads in the local time zone, not as stored', () => {
		const value = fieldValue('2026-12-05T20:00:00.000Z', 'revisit_at');
		expect(value).toMatch(/01:30:00.*GMT\+5:30/);
	});
});

describe('Given a changed deadline, stored in UTC', () => {
	it('When it is read as a value, then it reads in the local time zone, not as stored', () => {
		const value = fieldValue('2026-12-05T20:00:00.000Z', 'deadline_at');
		expect(value).toMatch(/01:30:00.*GMT\+5:30/);
	});
});

describe('Given a changed checklist, as the core gives its items (issue #335)', () => {
	const item = (number: number, text: string, state: string) => ({
		number,
		text,
		state,
		evidence: state === 'ticked' ? 'All green.' : null,
		reason: state === 'waived' ? 'Not needed.' : null,
		added_at: '2026-12-05T20:00:00.000Z',
		settled_at: state === 'open' ? null : '2026-12-05T21:00:00.000Z'
	});

	it('When it is read as a value, then each item reads as its text and whether it is open, ticked, or waived', () => {
		const value = fieldValue(
			[
				item(1, 'Run the tests', 'ticked'),
				item(2, 'Read the log', 'open'),
				item(3, 'Time it', 'waived')
			],
			'checklist'
		);

		expect(value).toBe('Run the tests (ticked), Read the log (open), Time it (waived)');
	});
});
