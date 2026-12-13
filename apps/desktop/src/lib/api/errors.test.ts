import { describe, expect, it } from 'vitest';
import { ApiError } from './errors';

// The test run pins its time zone to Asia/Kolkata, UTC+5:30 (vite.config.ts),
// so 20:00 UTC on 8 December is already 9 December there.
describe('Given a refusal whose message names a date from a UTC time', () => {
	it('When a deleted workspace is refused, then its message names the local date', () => {
		const error = ApiError.from({
			code: 'WORKSPACE_DELETED',
			message:
				"The user deleted the workspace 'shop' for /work/shop on 2026-12-08. Don't recreate it on your own: ask the user whether to start a new one, then run `orcnotes init` if they agree.",
			details: { workspace: 'shop', deleted_at: '2026-12-08T20:00:00.000Z' }
		});
		expect(error.message).toMatch(/on (9 Dec 2026|Dec 9, 2026)\./);
	});

	it('When a renamed workspace is refused, then its message names the local date', () => {
		const error = ApiError.from({
			code: 'WORKSPACE_RENAMED',
			message:
				"the workspace 'shop' is now named 'store': it was renamed on 2026-12-08 (a clearer name); run the command again with --workspace store",
			details: { workspace: 'shop', now: 'store', renamed_at: '2026-12-08T20:00:00.000Z' }
		});
		expect(error.message).toMatch(/renamed on (9 Dec 2026|Dec 9, 2026) \(/);
	});
});
