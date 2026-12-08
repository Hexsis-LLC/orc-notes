import { render } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { goto } from '$app/navigation';
import { deleteFixtureWorkspace, installFixtures } from '$lib/api/fixtures/index';
import { clearMocks, emitDataChanged } from '$lib/api/testing';
import { forgetFollowedDeletes } from '$lib/nav/deleted';
import { toasts } from '$lib/nav/toasts.svelte';
import { settle } from '$lib/testing/entries';
import List from './w/[workspace]/list/+page.svelte';
import ViewHarness from './ViewHarness.svelte';

const state = vi.hoisted(() => ({ url: new URL('http://app/w/orc-notes/list') }));
vi.mock('$app/state', () => ({
	page: {
		params: { workspace: 'orc-notes' },
		get url() {
			return state.url;
		},
		route: { id: '/w/[workspace]/list' },
		state: {}
	}
}));
vi.mock('$app/navigation', () => ({
	goto: vi.fn(),
	afterNavigate: vi.fn(),
	onNavigate: vi.fn(),
	beforeNavigate: vi.fn()
}));

/**
 * The window on orc-notes's list, over the sample data, when the CLI in
 * another process deletes orc-notes (workspace-delete FR-020, AC-013): the
 * data-folder watcher says the data changed, and the view's next read is
 * refused as deleted.
 */
describe("Given the window on orc-notes's list", () => {
	let restore: () => void = () => {};

	beforeEach(async () => {
		window.history.replaceState(null, '', '/w/orc-notes/list');
		localStorage.setItem('orcnotes.view.orc-notes', 'list');
		installFixtures();
		render(ViewHarness, { view: List, inWorkspace: true });
		await settle();
		restore = deleteFixtureWorkspace('orc-notes');
		await emitDataChanged();
		await settle();
	});

	afterEach(() => {
		restore();
		clearMocks();
		toasts.clear();
		forgetFollowedDeletes();
		localStorage.clear();
		vi.mocked(goto).mockClear();
		window.history.replaceState(null, '', '/');
	});

	it('When orc-notes is deleted elsewhere, then the app goes to the workspace list', () => {
		expect(vi.mocked(goto)).toHaveBeenCalledWith('/', { replaceState: true });
	});

	it('When orc-notes is deleted elsewhere, then a toast says it was deleted', () => {
		expect(toasts.items.map((toast) => toast.text)).toContain(
			'The workspace orc-notes was deleted'
		);
	});

	it('When orc-notes is deleted elsewhere, then its remembered view is forgotten', () => {
		expect(localStorage.getItem('orcnotes.view.orc-notes')).toBeNull();
	});
});

/**
 * A route to orc-notes after it was deleted, as a bookmark or an
 * `orcnotes://` reference opens it (workspace-delete FR-020): the app goes
 * to the workspace list, never to an error screen.
 */
describe('Given orc-notes was deleted before its list opens', () => {
	let restore: () => void = () => {};

	beforeEach(async () => {
		window.history.replaceState(null, '', '/w/orc-notes/list');
		installFixtures();
		restore = deleteFixtureWorkspace('orc-notes');
		render(ViewHarness, { view: List, inWorkspace: true });
		await settle();
	});

	afterEach(() => {
		restore();
		clearMocks();
		toasts.clear();
		forgetFollowedDeletes();
		vi.mocked(goto).mockClear();
		window.history.replaceState(null, '', '/');
	});

	it('When it opens, then the app goes to the workspace list', () => {
		expect(vi.mocked(goto)).toHaveBeenCalledWith('/', { replaceState: true });
	});

	it('When it opens, then no error screen shows', () => {
		expect(document.body.textContent).not.toContain("Couldn't open orc-notes");
	});
});
