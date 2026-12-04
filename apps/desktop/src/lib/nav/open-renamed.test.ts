import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { clearMocks, mockBackend } from '$lib/api/testing';
import { openReference } from './open';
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
