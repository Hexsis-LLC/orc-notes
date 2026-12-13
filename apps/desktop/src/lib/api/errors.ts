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
 * The refusals whose message names a date, each with the detail that holds
 * its time. The core writes the date of a UTC time, `YYYY-MM-DD`, for the
 * CLI's agents.
 */
const datedBy: Record<string, string> = {
	WORKSPACE_DELETED: 'deleted_at',
	WORKSPACE_RENAMED: 'renamed_at'
};

/**
 * `message` with the UTC date the core wrote replaced by the date in the
 * person's time zone, read from the refusal's time in `details`, since
 * people read every time in their own zone.
 */
function inLocalTime(code: string, message: string, details: Record<string, unknown> | null) {
	const at = details?.[datedBy[code] ?? ''];
	if (typeof at !== 'string' || Number.isNaN(Date.parse(at))) return message;
	// The core's date is the stored time's first ten characters.
	return message.replace(` on ${at.slice(0, 10)}`, ` on ${localDate(at)}`);
}

/** The codes that mean the database isn't ready, each with its own screen. */
export const databaseStateCodes = ['DATABASE_MISSING', 'DATABASE_TOO_OLD', 'DATABASE_TOO_NEW'];
