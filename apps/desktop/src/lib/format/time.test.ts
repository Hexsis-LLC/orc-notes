import { describe, expect, it } from 'vitest';
import {
	deadlineNow,
	dueText,
	exactTime,
	localDate,
	localDateTime,
	relativeTime,
	shortTime,
	waitedFor
} from './time';

const now = Date.parse('2026-11-29T12:00:00.000Z');

describe('Given a time relative to now', () => {
	it('When it is 30 seconds ago, then it reads "just now"', () => {
		expect(relativeTime('2026-11-29T11:59:30.000Z', now)).toBe('just now');
	});

	it('When it is 23 minutes ago, then it reads "23m ago"', () => {
		expect(relativeTime('2026-11-29T11:37:00.000Z', now)).toBe('23m ago');
	});

	it('When it is 5 hours ago, then it reads "5h ago"', () => {
		expect(relativeTime('2026-11-29T07:00:00.000Z', now)).toBe('5h ago');
	});

	it('When it is 3 days ago, then it reads "3d ago"', () => {
		expect(relativeTime('2026-11-26T12:00:00.000Z', now)).toBe('3d ago');
	});

	it('When it is in the future, then it reads "just now"', () => {
		expect(relativeTime('2026-11-29T12:05:00.000Z', now)).toBe('just now');
	});

	it('When it is 40 days ago, then it reads as a date', () => {
		expect(relativeTime('2026-10-20T12:00:00.000Z', now)).toContain('2026');
	});
});

describe('Given a time for a table column', () => {
	it('When it is 39 minutes ago, then it reads "39m"', () => {
		expect(shortTime('2026-11-29T11:21:00.000Z', now)).toBe('39m');
	});

	it('When it is 2 days ago, then it reads "2d"', () => {
		expect(shortTime('2026-11-27T12:00:00.000Z', now)).toBe('2d');
	});
});

// The test run pins its time zone to Asia/Kolkata, UTC+5:30 (vite.config.ts),
// so a time shown in UTC fails these.
describe('Given a time stored in UTC, read in Asia/Kolkata', () => {
	const late = '2026-12-08T20:00:00.000Z';

	it('When its exact time is shown, then it reads as the local time with its offset', () => {
		expect(exactTime(late)).toMatch(/01:30:00.*GMT\+5:30/);
	});

	it('When its date is shown, then it is the local date, a day after the UTC one', () => {
		expect(localDate(late)).toMatch(/\b9\b/);
	});
});

describe('Given how long an entry has waited', () => {
	it('When it began 40 seconds ago, then it reads "Waiting under a minute"', () => {
		expect(waitedFor('2026-11-29T11:59:20.000Z', now)).toBe('Waiting under a minute');
	});

	it('When it began a minute ago, then it reads "Waiting 1 minute"', () => {
		expect(waitedFor('2026-11-29T11:59:00.000Z', now)).toBe('Waiting 1 minute');
	});

	it('When it began 5 hours ago, then it reads "Waiting 5 hours"', () => {
		expect(waitedFor('2026-11-29T07:00:00.000Z', now)).toBe('Waiting 5 hours');
	});

	it('When it began 2 days and 3 hours ago, then it reads "Waiting 2 days"', () => {
		expect(waitedFor('2026-11-27T09:00:00.000Z', now)).toBe('Waiting 2 days');
	});
});

describe('Given a deadline relative to now', () => {
	it('When it is 5 hours away, then it reads "Due in 5 hours"', () => {
		expect(dueText('2026-11-29T17:00:00.000Z', now)).toBe('Due in 5 hours');
	});

	it('When it passed a day ago, then it reads "Overdue by 1 day"', () => {
		expect(dueText('2026-11-28T12:00:00.000Z', now)).toBe('Overdue by 1 day');
	});

	it.each([
		['a second short of 2 days', '2026-12-01T11:59:59.000Z', 'Due in 2 days'],
		['23 hours and 30 minutes', '2026-11-30T11:30:00.000Z', 'Due in 1 day'],
		['a second less than that', '2026-11-30T11:29:59.000Z', 'Due in 23 hours'],
		['59 minutes and 30 seconds', '2026-11-29T12:59:30.000Z', 'Due in 1 hour'],
		['a second less than that', '2026-11-29T12:59:29.000Z', 'Due in 59 minutes'],
		['59 seconds', '2026-11-29T12:00:59.000Z', 'Due in under a minute']
	])('When it is %s away, then it rounds to the nearest unit', (_, at, text) => {
		expect(dueText(at, now)).toBe(text);
	});

	it('When it passed almost 2 days ago, then its age rounds down', () => {
		expect(dueText('2026-11-27T12:00:01.000Z', now)).toBe('Overdue by 1 day');
	});
});

describe("Given an unfinished entry's deadline state as it was read", () => {
	it('When its deadline is still ahead, then the state stays as read', () => {
		expect(deadlineNow('near', '2026-11-29T17:00:00.000Z', now)).toBe('near');
	});

	it('When its deadline has passed since, then the state is passed', () => {
		expect(deadlineNow('near', '2026-11-29T11:00:00.000Z', now)).toBe('passed');
	});

	it('When it was finished and met, then the state stays met', () => {
		expect(deadlineNow('met', '2026-11-29T11:00:00.000Z', now)).toBe('met');
	});
});

describe('Given a time stored in UTC, read in Asia/Kolkata, as a date and time', () => {
	it('When it is shown, then it reads as the local date and time without seconds', () => {
		const shown = localDateTime('2026-12-08T20:00:00.000Z');
		expect([/\b9\b/.test(shown), /01:30(?!:)/.test(shown)]).toEqual([true, true]);
	});
});
