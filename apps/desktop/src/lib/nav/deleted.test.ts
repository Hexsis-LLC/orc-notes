import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { goto } from '$app/navigation';
import { ApiError } from '$lib/api/errors';
import { followDelete, forgetFollowedDeletes } from './deleted';
import { toasts } from './toasts.svelte';

vi.mock('$app/navigation', () => ({ goto: vi.fn() }));

const deletedRefusal = (workspace: string, at = '2026-12-08T10:00:00.000Z') =>
	new ApiError('WORKSPACE_DELETED', `The user deleted the workspace '${workspace}'.`, {
		workspace,
		deleted_at: at
	});

/** Whether the last follow left the route. */
let left: boolean;

/** Puts the window at `path`, as a view's route does. */
const at = (path: string) => window.history.replaceState(null, '', path);

afterEach(() => {
	vi.mocked(goto).mockClear();
	toasts.clear();
	forgetFollowedDeletes();
	localStorage.clear();
	at('/');
});

describe("Given a view of orc-notes's list", () => {
	beforeEach(() => {
		at('/w/orc-notes/list');
		localStorage.setItem('orcnotes.view.orc-notes', 'map');
		localStorage.setItem('orcnotes.camera.orc-notes/session/s1', '{"x":0,"y":0,"zoom":1}');
		left = followDelete(deletedRefusal('orc-notes'));
	});

	it('When orc-notes is refused as deleted, then the app goes to the workspace list', () => {
		expect(vi.mocked(goto)).toHaveBeenCalledWith('/', { replaceState: true });
	});

	it('When orc-notes is refused as deleted, then a toast says it was deleted', () => {
		expect(toasts.items.map((toast) => toast.text)).toEqual([
			'The workspace orc-notes was deleted'
		]);
	});

	it('When orc-notes is refused as deleted, then its remembered view is forgotten', () => {
		expect(localStorage.getItem('orcnotes.view.orc-notes')).toBeNull();
	});

	it("When orc-notes is refused as deleted, then its maps' pan and zoom are forgotten", () => {
		expect(localStorage.getItem('orcnotes.camera.orc-notes/session/s1')).toBeNull();
	});

	it('When orc-notes is refused as deleted, then the follower says it left the route', () => {
		expect(left).toBe(true);
	});
});

describe("Given a view of the Mac's orc-notes", () => {
	beforeEach(() => {
		at('/m/id-mac/w/orc-notes/map');
		followDelete(deletedRefusal('orc-notes'), 'id-mac');
	});

	it("When the Mac's orc-notes is refused as deleted, then the app goes to the workspace list", () => {
		expect(vi.mocked(goto)).toHaveBeenCalledWith('/', { replaceState: true });
	});
});

describe('Given a view of skills', () => {
	beforeEach(() => {
		at('/w/skills/list');
		left = followDelete(deletedRefusal('orc-notes'));
	});

	it('When orc-notes is refused as deleted, then the app stays where it is', () => {
		expect(vi.mocked(goto)).not.toHaveBeenCalled();
	});

	it('When orc-notes is refused as deleted, then the follower says it stayed', () => {
		expect(left).toBe(false);
	});
});

describe('Given one delete refused twice', () => {
	beforeEach(() => {
		at('/w/orc-notes/list');
		followDelete(deletedRefusal('orc-notes'));
		followDelete(deletedRefusal('orc-notes'));
	});

	it('Then it says so once', () => {
		expect(toasts.items).toHaveLength(1);
	});
});

describe('Given another refusal', () => {
	it('When it is followed, then nothing follows it', () => {
		expect(followDelete(new ApiError('WORKSPACE_NOT_FOUND', 'No workspace.', null))).toBe(false);
	});
});
