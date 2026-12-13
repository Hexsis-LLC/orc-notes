import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { setRenameFollower } from '$lib/api/commands';
import { clearMocks, mockBackend } from '$lib/api/testing';
import { forgetOldLinkExplained, openReference } from './open';
import { followRename, forgetFollowedRenames } from './renamed';
import { toasts } from './toasts.svelte';

const goto = vi.hoisted(() => vi.fn());
vi.mock('$app/navigation', () => ({ goto }));

describe('Given the workspace ws renamed to renamed (workspace-rename FR-018)', () => {
	beforeEach(() => {
		goto.mockReset();
		mockBackend({
			resolve_reference: ({ reference }) => {
				if (reference === 'orcnotes://renamed/entry/e1') return { route: '/w/renamed/entry/e1' };
				throw {
					code: 'WORKSPACE_RENAMED',
					message: "the workspace 'ws' is now named 'renamed'",
					details: { workspace: 'ws', now: 'renamed', renamed_at: 't' }
				};
			}
		});
	});

	afterEach(() => {
		clearMocks();
		toasts.clear();
		setRenameFollower(null);
		forgetFollowedRenames();
		forgetOldLinkExplained();
		history.replaceState({}, '', '/');
	});

	describe('When a reference to ws is opened while ws is on screen', () => {
		beforeEach(async () => {
			setRenameFollower(followRename);
			history.replaceState({}, '', '/w/ws/list');
			await openReference('orcnotes://ws/entry/e1');
		});

		it("Then the app goes only to the reference's place, never racing the follower", () => {
			expect(goto.mock.calls.map(([route]) => route)).toEqual(['/w/renamed/entry/e1']);
		});
	});

	describe('When an old OR Notes link to ws is opened', () => {
		beforeEach(async () => {
			await openReference('ornotes://ws/entry/e1');
		});

		it('Then the app opens the same place under the new name', () => {
			expect(goto).toHaveBeenCalledWith('/w/renamed/entry/e1');
		});

		it('Then the toast still explains the old link, with its Copy new link', () => {
			const explained = toasts.items.find((toast) => toast.text.includes('old OR Notes link'));
			expect(explained?.actions[0]?.label).toBe('Copy new link');
		});
	});

	describe('When a reference to ws is opened', () => {
		let opened: Awaited<ReturnType<typeof openReference>>;

		beforeEach(async () => {
			opened = await openReference('orcnotes://ws/entry/e1');
		});

		it('Then the app opens the same place under the new name', () => {
			expect(goto).toHaveBeenCalledWith('/w/renamed/entry/e1');
		});

		it('Then it opens', () => {
			expect(opened.ok).toBe(true);
		});

		it("Then no error says it couldn't open", () => {
			expect(toasts.items.filter((toast) => toast.tone === 'error')).toEqual([]);
		});
	});
});
