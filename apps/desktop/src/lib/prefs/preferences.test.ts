import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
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
