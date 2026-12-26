import { localDate } from '$lib/format/time';

/**
 * A failed command: the core's error code, message, and details, as the
 * command contract defines them.
 */
export class ApiError extends Error {
	readonly code: string;
	readonly details: Record<string, unknown> | null;
	/**
	 * Whether a follower left the route this refusal was for, so a view of
	 * it stays loading in place of showing it (workspace-delete FR-020).
	 */
	followed = false;

	constructor(code: string, message: string, details: Record<string, unknown> | null = null) {
		super(message);
		this.name = 'ApiError';
		this.code = code;
		this.details = details;
	}

	/** Turns whatever a rejected command gave into an ApiError. */
	static from(reason: unknown): ApiError {
		if (reason instanceof ApiError) return reason;
		if (reason && typeof reason === 'object' && 'code' in reason && 'message' in reason) {
			const { code, message, details } = reason as {
				code: unknown;
				message: unknown;
				details?: unknown;
			};
			const known =
				details && typeof details === 'object' ? (details as Record<string, unknown>) : null;
			return new ApiError(String(code), inLocalTime(String(code), String(message), known), known);
		}
		return new ApiError('UNKNOWN', reason instanceof Error ? reason.message : String(reason));
	}
}

/**
 * The refusals whose message names a date: the detail that holds its time,
 * the text that follows the date, and which end of the message the date is
 * nearer, past text the core copies in, such as a repository path before a
 * deleted workspace's date or a rename's reason after its date. The core
 * writes the date of a UTC time for the CLI's agents, as `YYYY-MM-DD` unless
 * `words` says it's written out; the desktop crate's tests pin that wording
 * (tests/workspace_delete.rs, tests/renamed.rs, tests/commands.rs).
 */
const datedBy: Record<string, { field: string; after: string; last: boolean; words?: boolean }> = {
	WORKSPACE_DELETED: { field: 'deleted_at', after: '.', last: true },
	WORKSPACE_RENAMED: { field: 'renamed_at', after: ' (', last: false },
	ENTRY_REMOVED: { field: 'deleted_at', after: ' and has', last: true, words: true }
};

/** The UTC date of `at` as the core writes it out, such as "3 January 2026". */
const utcDate = (at: string) =>
	new Intl.DateTimeFormat('en-GB', { dateStyle: 'long', timeZone: 'UTC' }).format(Date.parse(at));

/**
 * `message` with the UTC date the core wrote replaced by the date in the
 * person's time zone, read from the refusal's time in `details`, since
 * people read every time in their own zone.
 */
function inLocalTime(code: string, message: string, details: Record<string, unknown> | null) {
	const dated = datedBy[code];
	const at = dated && details?.[dated.field];
	if (!dated || typeof at !== 'string' || Number.isNaN(Date.parse(at))) return message;
	// Otherwise the core's date is the stored time's first ten characters.
	const written = ` on ${dated.words ? utcDate(at) : at.slice(0, 10)}${dated.after}`;
	const index = dated.last ? message.lastIndexOf(written) : message.indexOf(written);
	if (index < 0) return message;
	const local = ` on ${localDate(at)}${dated.after}`;
	return message.slice(0, index) + local + message.slice(index + written.length);
}

/**
 * Why `what` couldn't be opened, or `verb`, as a sentence for the page it would
 * be on or a toast. An entry removed for good is no failure, so its refusal
 * stands alone (prune-old-work FR-017).
 */
export function openFailure(what: string, error: ApiError, verb = 'open'): string {
	return error.code === 'ENTRY_REMOVED'
		? `${error.message}.`
		: `Couldn't ${verb} ${what}: ${error.message}`;
}

/** The codes that mean the database isn't ready, each with its own screen. */
export const databaseStateCodes = ['DATABASE_MISSING', 'DATABASE_TOO_OLD', 'DATABASE_TOO_NEW'];
