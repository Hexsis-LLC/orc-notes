import { describe, expect, it } from 'vitest';
import { exactTime, localDate, relativeTime, shortTime } from './time';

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
