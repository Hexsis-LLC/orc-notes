import { afterEach, describe, expect, it } from 'vitest';
import { ApiError } from './errors';
import { freshness, LiveQuery } from './live.svelte';

/** A deleted workspace's refusal, marked when the follower left its route. */
function deletedRefusal(followed: boolean): ApiError {
	const error = new ApiError(
		'WORKSPACE_DELETED',
		"The user deleted the workspace 'ws' on 2026-12-08.",
		{ workspace: 'ws', deleted_at: '2026-12-08T10:00:00.000Z' }
	);
	error.followed = followed;
	return error;
}

/**
 * While the follower leaves a deleted workspace for the workspace list, the
 * view's read is still loading: no error screen, and no failure counted
 * (workspace-delete FR-020).
 */
describe('Given a live read refused as a deleted workspace, whose route the follower left', () => {
	let query: LiveQuery<unknown>;

	afterEach(() => query.stop());

	async function act(): Promise<void> {
		query = new LiveQuery(() => Promise.reject(deletedRefusal(true)));
		await query.refetch();
	}

	it('Then it shows no error', async () => {
		await act();
		expect(query.error).toBeNull();
	});

	it('Then no failure is counted', async () => {
		await act();
		expect(freshness.failing).toBe(false);
	});
});

/** A refusal the follower didn't act on would otherwise load for good. */
describe('Given a live read refused as a deleted workspace, whose route the follower stayed on', () => {
	let query: LiveQuery<unknown>;

	afterEach(() => query.stop());

	async function act(): Promise<void> {
		query = new LiveQuery(() => Promise.reject(deletedRefusal(false)));
		await query.refetch();
	}

	it('Then it shows the error', async () => {
		await act();
		expect(query.error?.code).toBe('WORKSPACE_DELETED');
	});

	it('Then it stops loading', async () => {
		await act();
		expect(query.loading).toBe(false);
	});
});
