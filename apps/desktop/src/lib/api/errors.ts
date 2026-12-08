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
			return new ApiError(
				String(code),
				String(message),
				details && typeof details === 'object' ? (details as Record<string, unknown>) : null
			);
		}
		return new ApiError('UNKNOWN', reason instanceof Error ? reason.message : String(reason));
	}
}

/** The codes that mean the database isn't ready, each with its own screen. */
export const databaseStateCodes = ['DATABASE_MISSING', 'DATABASE_TOO_OLD', 'DATABASE_TOO_NEW'];
