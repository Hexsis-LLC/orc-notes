import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { ApiError } from '$lib/api/errors';
import { toasts } from './toasts.svelte';
import { followRename, forgetFollowedRenames } from './renamed';

const goto = vi.hoisted(() => vi.fn());
vi.mock('$app/navigation', () => ({ goto }));

/** The core's refusal of the former name `from`, now `to`, renamed at `at`. */
function renamedError(from = 'ws', to = 'renamed', at = '2026-12-04T10:00:00.000Z'): ApiError {
	return new ApiError('WORKSPACE_RENAMED', `the workspace '${from}' is now named '${to}'`, {
		workspace: from,
		now: to,
		renamed_at: at
	});
}

function at(path: string): void {
	history.replaceState({}, '', path);
}

describe('Given the workspace ws renamed to renamed (workspace-rename FR-018, FR-019)', () => {
	beforeEach(() => {
		goto.mockReset();
		localStorage.clear();
		forgetFollowedRenames();
	});

	afterEach(() => {
		toasts.clear();
		at('/');
	});

	describe('When a command refuses ws while ws is on screen', () => {
		beforeEach(() => {
			at('/w/ws/list?session=s1');
			followRename(renamedError());
		});

		it('Then the app opens the same place under the new name, in place of that history entry, keeping focus and scroll', () => {
			expect(goto).toHaveBeenCalledWith('/w/renamed/list?session=s1', {
				replaceState: true,
				keepFocus: true,
				noScroll: true
			});
		});

		it('Then a toast says the workspace is now renamed', () => {
			expect(toasts.items.map((toast) => toast.text)).toEqual(['The workspace ws is now renamed.']);
		});

		it('Then the toast is no error, so the rename never reads as a delete', () => {
			expect(toasts.items.map((toast) => toast.tone)).toEqual(['info']);
		});
	});

	describe('When several commands refuse ws for the same rename', () => {
		beforeEach(() => {
			at('/w/ws/map');
			followRename(renamedError());
			followRename(renamedError());
		});

		it('Then the toast shows once', () => {
			expect(toasts.items).toHaveLength(1);
		});
	});

	describe('When ws becomes renamed, then ws again, then renamed again', () => {
		beforeEach(() => {
			at('/');
			followRename(renamedError('ws', 'renamed', '2026-12-04T10:00:00.000Z'));
			followRename(renamedError('renamed', 'ws', '2026-12-04T11:00:00.000Z'));
			followRename(renamedError('ws', 'renamed', '2026-12-04T12:00:00.000Z'));
		});

		it('Then each rename says itself', () => {
			expect(toasts.items.map((toast) => toast.text)).toEqual([
				'The workspace renamed is now ws.',
				'The workspace ws is now renamed.'
			]);
		});
	});

	describe('When a command refuses ws while another workspace is on screen', () => {
		beforeEach(() => {
			at('/w/other/list');
			followRename(renamedError());
		});

		it('Then the app stays where it is', () => {
			expect(goto).not.toHaveBeenCalled();
		});
	});

	describe('When ws had a remembered view', () => {
		beforeEach(() => {
			localStorage.setItem('orcnotes.view.ws', 'map');
			at('/');
			followRename(renamedError());
		});

		it('Then the view is remembered for renamed', () => {
			expect(localStorage.getItem('orcnotes.view.renamed')).toBe('map');
		});

		it("Then ws's key is removed", () => {
			expect(localStorage.getItem('orcnotes.view.ws')).toBeNull();
		});
	});

	describe('When both names had a remembered view', () => {
		beforeEach(() => {
			localStorage.setItem('orcnotes.view.ws', 'map');
			localStorage.setItem('orcnotes.view.renamed', 'kanban');
			at('/');
			followRename(renamedError());
		});

		it('Then renamed keeps its own view', () => {
			expect(localStorage.getItem('orcnotes.view.renamed')).toBe('kanban');
		});
	});

	describe('When storage fails', () => {
		beforeEach(() => {
			vi.spyOn(Storage.prototype, 'getItem').mockImplementation(() => {
				throw new Error('storage is off');
			});
			at('/w/ws/list');
		});

		afterEach(() => {
			vi.restoreAllMocks();
		});

		it('Then the app still follows the rename', () => {
			followRename(renamedError());
			expect(goto).toHaveBeenCalledWith('/w/renamed/list', {
				replaceState: true,
				keepFocus: true,
				noScroll: true
			});
		});
	});

	describe('When another refusal comes', () => {
		it('Then it is not followed', () => {
			at('/w/ws/list');
			const followed = followRename(new ApiError('ENTRY_NOT_FOUND', 'no entry e9'));
			expect([followed, goto.mock.calls.length, toasts.items.length]).toEqual([false, 0, 0]);
		});
	});
});

// Omarchy's ws, read from its copy, renamed there; this machine has a ws of
// its own (sync-service FR-030).
describe("Given Omarchy's ws renamed to renamed while this machine has its own ws", () => {
	const omarchy = 'id-omarchy';

	beforeEach(() => {
		goto.mockReset();
		localStorage.clear();
		forgetFollowedRenames();
		localStorage.setItem('orcnotes.view.ws', 'kanban');
		localStorage.setItem(`orcnotes.view.ws@${omarchy}`, 'map');
	});

	afterEach(() => {
		toasts.clear();
		at('/');
	});

	describe("When a read of Omarchy's ws is refused while it is on screen", () => {
		beforeEach(() => {
			at(`/m/${omarchy}/w/ws/list?session=s1`);
			followRename(renamedError(), omarchy);
		});

		it("Then the app opens the same place under Omarchy's new name", () => {
			expect(goto).toHaveBeenCalledWith(`/m/${omarchy}/w/renamed/list?session=s1`, {
				replaceState: true,
				keepFocus: true,
				noScroll: true
			});
		});

		it("Then Omarchy's remembered view moves to its new name", () => {
			expect(localStorage.getItem(`orcnotes.view.renamed@${omarchy}`)).toBe('map');
		});

		it("Then this machine's ws keeps its own remembered view", () => {
			expect(localStorage.getItem('orcnotes.view.ws')).toBe('kanban');
		});
	});

	describe("When a read of Omarchy's ws is refused while this machine's ws is on screen", () => {
		beforeEach(() => {
			at('/w/ws/list');
			followRename(renamedError(), omarchy);
		});

		it('Then the app stays where it is', () => {
			expect(goto).not.toHaveBeenCalled();
		});
	});
});
