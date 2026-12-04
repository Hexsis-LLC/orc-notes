import { afterEach, describe, expect, it } from 'vitest';
import { freshness, LiveQuery } from './live.svelte';

/**
 * While the follower replaces a route that names a workspace's former name,
 * the view's read is still loading: no error line, and no failure counted
 * (workspace-rename FR-018, review of #131).
 */
describe('Given a live read refused as a former name', () => {
	let query: LiveQuery<unknown>;

	afterEach(() => query.stop());

	async function act(): Promise<void> {
		query = new LiveQuery(() =>
			Promise.reject({
				code: 'WORKSPACE_RENAMED',
				message: "the workspace 'ws' is now named 'renamed'",
				details: { workspace: 'ws', now: 'renamed', renamed_at: 't' }
			})
		);
		await query.refetch();
	}

	it('Then it shows no error', async () => {
		await act();
		expect(query.error).toBeNull();
	});

	it('Then it is still loading', async () => {
		await act();
		expect(query.loading).toBe(true);
	});

	it('Then no failure is counted', async () => {
		await act();
		expect(freshness.failing).toBe(false);
	});
});
