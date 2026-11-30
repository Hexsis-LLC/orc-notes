import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { lastView, rememberCamera, rememberedCamera, rememberView } from './preferences.svelte';

describe('Given a workspace last viewed as a map', () => {
	beforeEach(() => {
		localStorage.clear();
		rememberView('or-notes', 'map');
	});

	it('When it opens again, then it opens in the map view', () => {
		expect(lastView('or-notes')).toBe('map');
	});

	it('When a second workspace opens, then it opens in the list view', () => {
		expect(lastView('skills')).toBe('list');
	});
});

describe('Given a stored view the app does not know', () => {
	it('When the workspace opens, then it opens in the list view', () => {
		localStorage.setItem('orcnotes.view.or-notes', 'gallery');

		expect(lastView('or-notes')).toBe('list');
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
		expect(() => rememberView('or-notes', 'kanban')).not.toThrow();
	});

	it('When the workspace opens, then it opens in the list view', () => {
		expect(lastView('or-notes')).toBe('list');
	});
});

describe("Given a session's map panned and zoomed to (-120, 40) at 50%", () => {
	beforeEach(() => {
		localStorage.clear();
		rememberCamera('or-notes/session/s1', { x: -120, y: 40, zoom: 0.5 });
	});

	it('When that map opens again, then it opens where it was left', () => {
		expect(rememberedCamera('or-notes/session/s1')).toEqual({ x: -120, y: 40, zoom: 0.5 });
	});

	it("When the workspace's map opens, then it has no remembered view", () => {
		expect(rememberedCamera('or-notes')).toBeNull();
	});
});

describe('Given a stored map view that is not a camera', () => {
	it('When the map opens, then it has no remembered view', () => {
		localStorage.setItem('orcnotes.camera.or-notes', '{"x":0,"y":0,"zoom":"far"}');

		expect(rememberedCamera('or-notes')).toBeNull();
	});
});
