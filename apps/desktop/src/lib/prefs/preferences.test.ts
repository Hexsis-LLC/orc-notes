import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
	forgetDeleted,
	forgetWorkspace,
	lastView,
	moveViews,
	rememberCamera,
	rememberedCamera,
	rememberView,
	SidebarWidthPreference
} from './preferences.svelte';

describe('Given a workspace last viewed as a map', () => {
	beforeEach(() => {
		localStorage.clear();
		rememberView('orc-notes', 'map');
	});

	it('When it opens again, then it opens in the map view', () => {
		expect(lastView('orc-notes')).toBe('map');
	});

	it('When a second workspace opens, then it opens in the list view', () => {
		expect(lastView('skills')).toBe('list');
	});
});

describe('Given a stored view the app does not know', () => {
	it('When the workspace opens, then it opens in the list view', () => {
		localStorage.setItem('orcnotes.view.orc-notes', 'gallery');

		expect(lastView('orc-notes')).toBe('list');
	});
});

describe('Given storage that fails', () => {
	beforeEach(() => {
		vi.spyOn(Storage.prototype, 'getItem').mockImplementation(() => {
			throw new Error('storage is unavailable');
		});
		vi.spyOn(Storage.prototype, 'setItem').mockImplementation(() => {
			throw new Error('storage is unavailable');
		});
	});

	afterEach(() => vi.restoreAllMocks());

	it('When a view is remembered, then nothing throws', () => {
		expect(() => rememberView('orc-notes', 'kanban')).not.toThrow();
	});

	it('When the workspace opens, then it opens in the list view', () => {
		expect(lastView('orc-notes')).toBe('list');
	});

	it('When a sidebar width is set, then nothing throws', () => {
		expect(() => new SidebarWidthPreference().set(320)).not.toThrow();
	});

	it('When the app opens, then the sidebar is 240 px wide', () => {
		expect(new SidebarWidthPreference().width).toBe(240);
	});
});

describe('Given the sidebar set to 320 px wide', () => {
	beforeEach(() => {
		localStorage.clear();
		new SidebarWidthPreference().set(320);
	});

	it('When the app opens again, then the sidebar is 320 px wide', () => {
		expect(new SidebarWidthPreference().width).toBe(320);
	});
});

describe.each([
	['wider than the widest', '9999'],
	['narrower than the narrowest', '150'],
	['not a number', 'wide'],
	['not a whole number', '260.5'],
	['empty', '']
])('Given a stored sidebar width that is %s', (_, stored) => {
	it('When the app opens, then the sidebar is 240 px wide', () => {
		localStorage.setItem('orcnotes.sidebarWidth', stored);

		expect(new SidebarWidthPreference().width).toBe(240);
	});
});

describe("Given a session's map panned and zoomed to (-120, 40) at 50%", () => {
	beforeEach(() => {
		localStorage.clear();
		rememberCamera('orc-notes/session/s1', { x: -120, y: 40, zoom: 0.5 });
	});

	it('When that map opens again, then it opens where it was left', () => {
		expect(rememberedCamera('orc-notes/session/s1')).toEqual({ x: -120, y: 40, zoom: 0.5 });
	});

	it("When the workspace's map opens, then it has no remembered view", () => {
		expect(rememberedCamera('orc-notes')).toBeNull();
	});
});

describe('Given a stored map view that is not a camera', () => {
	it('When the map opens, then it has no remembered view', () => {
		localStorage.setItem('orcnotes.camera.orc-notes', '{"x":0,"y":0,"zoom":"far"}');

		expect(rememberedCamera('orc-notes')).toBeNull();
	});
});

// Views are kept by workspace key, so another machine's rename moves only
// that machine's (sync-service FR-030).
describe("Given this machine's ws as a Kanban and Omarchy's ws as a map, then Omarchy's renamed", () => {
	beforeEach(() => {
		localStorage.clear();
		rememberView('ws', 'kanban');
		rememberView('ws@id-omarchy', 'map');
		moveViews([
			{ name: 'ws', former_names: [], read_only: false, machine: null },
			{
				name: 'renamed',
				former_names: ['ws'],
				read_only: true,
				machine: { id: 'id-omarchy' }
			}
		]);
	});

	it("When Omarchy's opens, then it opens in the map view", () => {
		expect(lastView('renamed@id-omarchy')).toBe('map');
	});

	it("When this machine's ws opens, then it still opens in the Kanban", () => {
		expect(lastView('ws')).toBe('kanban');
	});
});

/** Everything the storage keeps for ws, and for its neighbours. */
function rememberAround(): void {
	localStorage.clear();
	localStorage.setItem('orcnotes.view.ws', 'map');
	localStorage.setItem('orcnotes.camera.ws', '{"x":0,"y":0,"zoom":1}');
	localStorage.setItem('orcnotes.camera.ws/entry/e1', '{"x":0,"y":0,"zoom":1}');
	localStorage.setItem('orcnotes.camera.ws/session/s1', '{"x":0,"y":0,"zoom":1}');
	localStorage.setItem('orcnotes.camera.ws-two', '{"x":0,"y":0,"zoom":1}');
	localStorage.setItem('orcnotes.camera.ws@id-mac', '{"x":0,"y":0,"zoom":1}');
	localStorage.setItem('orcnotes.view.ws@id-mac', 'kanban');
}

describe("Given ws remembered as a map, with its maps, ws-two and the Mac's ws", () => {
	beforeEach(() => {
		rememberAround();
		forgetWorkspace('ws');
	});

	afterEach(() => localStorage.clear());

	it("When ws is forgotten, then only ws-two and the Mac's ws are kept", () => {
		expect(Object.keys(localStorage).sort()).toEqual([
			'orcnotes.camera.ws-two',
			'orcnotes.camera.ws@id-mac',
			'orcnotes.view.ws@id-mac'
		]);
	});
});

const DELETED_AT = '2026-12-08T10:00:00.000Z';
const deletedWs = [{ workspace: 'ws', machine: null, deleted_at: DELETED_AT }];
const listedWs = { name: 'ws', read_only: false, machine: null };

describe("Given ws remembered, and the record of deletions naming ws and the Mac's ws", () => {
	afterEach(() => localStorage.clear());

	it("When the list holds neither, then the Mac's ws is forgotten by its machine", () => {
		rememberAround();
		forgetDeleted([{ workspace: 'ws', machine: 'id-mac', deleted_at: DELETED_AT }], []);
		expect(localStorage.getItem('orcnotes.view.ws@id-mac')).toBeNull();
	});

	it('When the list first holds a new ws, then what was remembered is forgotten', () => {
		rememberAround();
		forgetDeleted(deletedWs, [listedWs]);
		expect(localStorage.getItem('orcnotes.view.ws')).toBeNull();
	});

	it("When the list holds the new ws again, then the new ws's own view is kept", () => {
		rememberAround();
		forgetDeleted(deletedWs, [listedWs]);
		localStorage.setItem('orcnotes.view.ws', 'kanban');
		forgetDeleted(deletedWs, [listedWs]);
		expect(localStorage.getItem('orcnotes.view.ws')).toBe('kanban');
	});

	it("When one sync fetches the Mac's delete of ws and its new ws, then the Mac's old view is forgotten", () => {
		rememberAround();
		forgetDeleted(
			[{ workspace: 'ws', machine: 'id-mac', deleted_at: DELETED_AT }],
			[{ name: 'ws', read_only: true, machine: { id: 'id-mac' } }]
		);
		expect(localStorage.getItem('orcnotes.view.ws@id-mac')).toBeNull();
	});

	it('When the new ws is deleted too, then its marker is forgotten with it', () => {
		rememberAround();
		forgetDeleted(deletedWs, [listedWs]);
		forgetDeleted(deletedWs, []);
		expect(localStorage.getItem('orcnotes.forgot.ws')).toBeNull();
	});
});
