import { afterEach, describe, expect, it } from 'vitest';
import { freshness, LiveQuery } from './live.svelte';

/**
 * While the follower leaves a deleted workspace for the workspace list, the
 * view's read is still loading: no error screen, and no failure counted
 * (workspace-delete FR-020).
 */
describe('Given a live read refused as a deleted workspace', () => {
	let query: LiveQuery<unknown>;

	afterEach(() => query.stop());

	async function act(): Promise<void> {
		query = new LiveQuery(() =>
			Promise.reject({
				code: 'WORKSPACE_DELETED',
				message: "The user deleted the workspace 'ws' on 2026-12-08.",
				details: { workspace: 'ws', deleted_at: '2026-12-08T10:00:00.000Z' }
			})
		);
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
