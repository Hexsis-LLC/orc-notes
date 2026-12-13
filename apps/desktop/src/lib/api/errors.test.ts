import { describe, expect, it } from 'vitest';
import { localDate } from '$lib/format/time';
import { ApiError } from './errors';

// The test run pins its time zone to Asia/Kolkata, UTC+5:30 (vite.config.ts),
// so 20:00 UTC on 8 December is already 9 December there. The expected date
// comes from localDate, so the tests hold in any locale.
const at = '2026-12-08T20:00:00.000Z';

/** The core's WORKSPACE_DELETED refusal of `workspace`, at `root`. */
function deleted(workspace: string, root: string): ApiError {
	return ApiError.from({
		code: 'WORKSPACE_DELETED',
		message: `The user deleted the workspace '${workspace}' for ${root} on 2026-12-08. Don't recreate it on your own: ask the user whether to start a new one, then run \`orcnotes init\` if they agree.`,
		details: { workspace, repo_root: root, deleted_at: at }
	});
}

/** The core's WORKSPACE_RENAMED refusal of `shop`, renamed for `reason`. */
function renamed(reason: string): ApiError {
	return ApiError.from({
		code: 'WORKSPACE_RENAMED',
		message: `the workspace 'shop' is now named 'store': it was renamed on 2026-12-08 (${reason}); run the command again with --workspace store`,
		details: { workspace: 'shop', now: 'store', renamed_at: at }
	});
}

describe('Given a refusal whose message names a date from a UTC time', () => {
	it('When a deleted workspace is refused, then its message names the local date', () => {
		expect(deleted('shop', '/work/shop').message).toContain(` on ${localDate(at)}. Don't`);
	});

	it('When a renamed workspace is refused, then its message names the local date', () => {
		expect(renamed('a clearer name').message).toContain(`renamed on ${localDate(at)} (`);
	});
});

describe('Given a refusal whose own text holds " on " and the same UTC date', () => {
	it("When a deleted workspace's repository path holds it, then the path is kept as it is", () => {
		const root = '/work/notes on 2026-12-08';
		expect(deleted('notes', root).message).toContain(`for ${root} on ${localDate(at)}.`);
	});

	it("When a rename's reason holds it, then the reason is kept as it is", () => {
		const reason = 'moved on 2026-12-08 (twice)';
		expect(renamed(reason).message).toContain(`renamed on ${localDate(at)} (${reason});`);
	});
});
