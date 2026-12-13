/**
 * Times as people read them: relative on screen, with the exact time on
 * hover (FR-004). Times arrive as RFC 3339 strings in UTC, and every one is
 * shown in the person's own time zone, never in UTC.
 */
const MINUTE = 60_000;
const HOUR = 60 * MINUTE;
const DAY = 24 * HOUR;

/** "just now", "5m ago", "3h ago", "2d ago", or a date for anything older than 30 days. */
export function relativeTime(iso: string, now: number): string {
	const then = Date.parse(iso);
	const elapsed = Math.max(0, now - then);
	if (elapsed < MINUTE) return 'just now';
	if (elapsed < HOUR) return `${Math.floor(elapsed / MINUTE)}m ago`;
	if (elapsed < DAY) return `${Math.floor(elapsed / HOUR)}h ago`;
	if (elapsed < 30 * DAY) return `${Math.floor(elapsed / DAY)}d ago`;
	return new Intl.DateTimeFormat(undefined, {
		day: 'numeric',
		month: 'short',
		year: 'numeric'
	}).format(then);
}

/**
 * The exact time in the person's time zone, with its offset, such as
 * "29 Nov 2026, 05:12:03 GMT+5:30": an RFC 3339 string or milliseconds since
 * the epoch.
 */
export function exactTime(at: string | number): string {
	return new Intl.DateTimeFormat(undefined, {
		day: 'numeric',
		month: 'short',
		year: 'numeric',
		hour: '2-digit',
		minute: '2-digit',
		second: '2-digit',
		timeZoneName: 'short'
	}).format(typeof at === 'number' ? at : Date.parse(at));
}

/** The date in the person's time zone, such as "9 Dec 2026". */
export function localDate(iso: string): string {
	return new Intl.DateTimeFormat(undefined, {
		day: 'numeric',
		month: 'short',
		year: 'numeric'
	}).format(Date.parse(iso));
}

/** A compact relative time for table columns: "now", "5m", "3h", "2d", or a short date. */
export function shortTime(iso: string, now: number): string {
	const then = Date.parse(iso);
	const elapsed = Math.max(0, now - then);
	if (elapsed < MINUTE) return 'now';
	if (elapsed < HOUR) return `${Math.floor(elapsed / MINUTE)}m`;
	if (elapsed < DAY) return `${Math.floor(elapsed / HOUR)}h`;
	if (elapsed < 30 * DAY) return `${Math.floor(elapsed / DAY)}d`;
	return new Intl.DateTimeFormat(undefined, { day: 'numeric', month: 'short' }).format(then);
}
