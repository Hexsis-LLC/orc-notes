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

	describe('When a reference to it names it in other capitals (issue #404)', () => {
		beforeEach(async () => {
			await openReference('orcnotes://WS/entry/e1');
		});

		it('Then the app opens the same place under the new name', () => {
			expect(goto).toHaveBeenCalledWith('/w/renamed/entry/e1');
		});
	});
});

// This machine is Mac, and the backend refuses either machine's former name
// the same way. Each reference here names its machine, so no refusal says
// whose rename it is (issue #327); one does only for another machine's rename
// reached by a reference that names none (issue #333).
describe('Given Omarchy renamed its ws to theirs, and this machine its own ws to mine', () => {
	const omarchy = 'id-omarchy';

	beforeEach(() => {
		goto.mockReset();
		localStorage.clear();
		localStorage.setItem('orcnotes.view.ws', 'kanban');
		localStorage.setItem(`orcnotes.view.ws@${omarchy}`, 'map');
		setRenameFollower(followRename);
		mockBackend({
			resolve_reference: ({ reference }) => {
				if (reference === 'orcnotes://Omarchy@theirs/entry/e1')
					return { route: `/m/${omarchy}/w/theirs/entry/e1` };
				if (reference === 'orcnotes://Mac@mine/entry/e1') return { route: '/w/mine/entry/e1' };
				const now = { 'orcnotes://Omarchy@ws': 'theirs', 'orcnotes://Mac@ws': 'mine' }[
					String(reference).split('/entry/')[0]
				];
				if (!now) throw { code: 'ENTRY_NOT_FOUND', message: 'no entry e9', details: null };
				throw {
					code: 'WORKSPACE_RENAMED',
					message: `the workspace 'ws' is now named '${now}'`,
					details: { workspace: 'ws', now, renamed_at: 't' }
				};
			}
		});
	});

	afterEach(() => {
		clearMocks();
		toasts.clear();
		setRenameFollower(null);
		forgetFollowedRenames();
		localStorage.clear();
	});

	describe("When a reference to Omarchy's ws is opened", () => {
		beforeEach(async () => {
			await openReference('orcnotes://Omarchy@ws/entry/e1');
		});

		it('Then the app opens the same place under the new name on Omarchy', () => {
			expect(goto.mock.calls.map(([route]) => route)).toEqual([`/m/${omarchy}/w/theirs/entry/e1`]);
		});

		it('Then the only toast says the workspace is now theirs', () => {
			expect(toasts.items.map((toast) => toast.text)).toEqual(['The workspace ws is now theirs.']);
		});

		it("Then this machine's remembered view stays", () => {
			expect(localStorage.getItem('orcnotes.view.ws')).toBe('kanban');
		});

		it("Then Omarchy's remembered view moves to its new name", () => {
			expect(localStorage.getItem(`orcnotes.view.theirs@${omarchy}`)).toBe('map');
		});
	});

	describe("When a reference that names this machine's ws is opened", () => {
		beforeEach(async () => {
			await openReference('orcnotes://Mac@ws/entry/e1');
		});

		it('Then the app opens the same place under the new name here', () => {
			expect(goto.mock.calls.map(([route]) => route)).toEqual(['/w/mine/entry/e1']);
		});

		it("Then this machine's remembered view moves to its new name", () => {
			expect(localStorage.getItem('orcnotes.view.mine')).toBe('kanban');
		});

		it("Then Omarchy's remembered view stays", () => {
			expect(localStorage.getItem(`orcnotes.view.ws@${omarchy}`)).toBe('map');
		});
	});

	describe("When a reference to a missing entry in Omarchy's ws is opened", () => {
		beforeEach(async () => {
			await openReference('orcnotes://Omarchy@ws/entry/e9');
		});

		it('Then a toast still says the workspace is now theirs', () => {
			expect(toasts.items.map((toast) => toast.text)).toContain('The workspace ws is now theirs.');
		});

		it("Then this machine's remembered view stays", () => {
			expect(localStorage.getItem('orcnotes.view.ws')).toBe('kanban');
		});
	});
});

// The core refuses a reference whose machine name has a character it would have
// percent-encoded, such as an apostrophe or a space.
describe("Given only Ana's Mac had ws and renamed it to theirs, a name this machine's own workspace has (issue #333)", () => {
	const ana = 'id-ana';

	beforeEach(() => {
		goto.mockReset();
		localStorage.clear();
		localStorage.setItem(`orcnotes.view.ws@${ana}`, 'map');
		mockBackend({
			resolve_reference: ({ reference }) => {
				if (reference === 'orcnotes://theirs/entry/e1') return { route: '/w/theirs/entry/e1' };
				if (reference === 'orcnotes://Ana%27s%20Mac@theirs/entry/e1')
					return { route: `/m/${ana}/w/theirs/entry/e1` };
				throw {
					code: 'WORKSPACE_RENAMED',
					message: "the workspace 'ws' is now named 'theirs'",
					details: { workspace: 'ws', now: 'theirs', renamed_at: 't', machine: "Ana's Mac" }
				};
			}
		});
	});

	afterEach(() => {
		clearMocks();
		toasts.clear();
		forgetFollowedRenames();
		localStorage.clear();
	});

	describe('When a reference to ws that names no machine is opened', () => {
		beforeEach(async () => {
			await openReference('orcnotes://ws/entry/e1');
		});

		it("Then the app opens Ana's Mac's theirs, not this machine's", () => {
			expect(goto.mock.calls.map(([route]) => route)).toEqual([`/m/${ana}/w/theirs/entry/e1`]);
		});

		it("Then Ana's Mac's remembered view moves to its new name", () => {
			expect(localStorage.getItem(`orcnotes.view.theirs@${ana}`)).toBe('map');
		});
	});
});
