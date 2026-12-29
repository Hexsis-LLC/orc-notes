/**
 * Times as people read them: relative on screen, with the exact time on
 * hover (FR-004). Times arrive as RFC 3339 strings in UTC, and every one is
 * shown in the person's own time zone, never in UTC.
 */
import type { DeadlineState } from '$lib/api';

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

/**
 * The date and time in the person's time zone, to the minute, such as
 * "18 Dec 2026, 09:00", for a time people plan around, like a deadline.
 */
export function localDateTime(iso: string): string {
	return new Intl.DateTimeFormat(undefined, {
		day: 'numeric',
		month: 'short',
		year: 'numeric',
		hour: '2-digit',
		minute: '2-digit'
	}).format(Date.parse(iso));
}

const count = (n: number, unit: string) => `${n} ${unit}${n === 1 ? '' : 's'}`;

/** A length of time in words, to its largest whole unit: "under a minute", "5 minutes", "1 hour", "2 days". */
function span(ms: number): string {
	if (ms < MINUTE) return 'under a minute';
	if (ms < HOUR) return count(Math.floor(ms / MINUTE), 'minute');
	if (ms < DAY) return count(Math.floor(ms / HOUR), 'hour');
	return count(Math.floor(ms / DAY), 'day');
}

/**
 * How long is left, in words, rounded to the nearest unit as the CLI rounds
 * it (agent-paper-cuts FR-043): a second short of 2 days is "2 days".
 */
function left(ms: number): string {
	if (ms < MINUTE) return 'under a minute';
	const [minutes, hours] = [Math.round(ms / MINUTE), Math.round(ms / HOUR)];
	if (minutes < 60) return count(minutes, 'minute');
	if (hours < 24) return count(hours, 'hour');
	return count(Math.round(ms / DAY), 'day');
}

/** How long an entry has waited on the person since `iso`: "Waiting 2 days" (wake-triggers-deadlines FR-027). */
export function waitedFor(iso: string, now: number): string {
	return `Waiting ${span(Math.max(0, now - Date.parse(iso)))}`;
}

/** A deadline against now: "Due in 5 hours", or "Overdue by 1 day" once it has passed. */
export function dueText(iso: string, now: number): string {
	const ahead = Date.parse(iso) - now;
	return ahead > 0 ? `Due in ${left(ahead)}` : `Overdue by ${span(-ahead)}`;
}

/**
 * An entry's deadline state now: the state the core read, except that an
 * unfinished entry's deadline that has passed since reads as passed, and a
 * later one whose `nearAt`, the time it comes within the workspace's
 * warning, has come reads as near, so the view stays right while it's open.
 */
export function deadlineNow(
	state: DeadlineState,
	iso: string,
	now: number,
	nearAt?: string | null
): DeadlineState {
	if ((state === 'near' || state === 'later') && Date.parse(iso) <= now) return 'passed';
	if (state === 'later' && nearAt && Date.parse(nearAt) <= now) return 'near';
	return state;
}

/**
 * Whether an entry read as parked is still parked now: a park ends at the
 * earlier of its revisit time and its trigger's finish, so once the revisit
 * time has passed it has ended. A trigger's finish is a write, which reads
 * the entry again.
 */
export function parkedNow(parked: boolean, revisitAt: string | null | undefined, now: number) {
	return parked && !(revisitAt && Date.parse(revisitAt) <= now);
}
