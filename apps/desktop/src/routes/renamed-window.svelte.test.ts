import { render, screen } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { api } from '$lib/api';
import { installFixtures, renameFixtureWorkspace } from '$lib/api/fixtures/index';
import { clearMocks, emitDataChanged } from '$lib/api/testing';
import { forgetFollowedRenames } from '$lib/nav/renamed';
import { toasts } from '$lib/nav/toasts.svelte';
import { settle } from '$lib/testing/entries';
import ViewHarness from './ViewHarness.svelte';
import Waiting from './waiting/+page.svelte';

const state = vi.hoisted(() => ({ url: new URL('http://app/waiting') }));
vi.mock('$app/state', () => ({
	page: {
		params: {},
		get url() {
			return state.url;
		},
		route: { id: '/waiting' },
		state: {}
	}
}));
vi.mock('$app/navigation', () => ({
	goto: vi.fn(),
	afterNavigate: vi.fn(),
	onNavigate: vi.fn(),
	beforeNavigate: vi.fn()
}));

/** The window, sidebar and all, on Waiting on you, over the sample data. */
describe('Given the window on Waiting on you (workspace-rename FR-017, FR-018)', () => {
	let restore: () => void = () => {};

	beforeEach(async () => {
		installFixtures();
		render(ViewHarness, { view: Waiting, inWorkspace: false });
		await settle();
	});

	afterEach(() => {
		restore();
		clearMocks();
		toasts.clear();
		forgetFollowedRenames();
	});

	describe('When an agent renames orc-notes to renamed-notes', () => {
		beforeEach(async () => {
			restore = renameFixtureWorkspace('orc-notes', 'renamed-notes');
			await emitDataChanged();
			await settle();
		});

		it('Then the sidebar names renamed-notes', () => {
			const sidebar = screen.getByRole('navigation', { name: /workspaces/i });
			expect(sidebar.textContent).toContain('renamed-notes');
		});

		// Omarchy's own orc-notes, read from its copy, keeps its name
		// (sync-service FR-030): only this machine's workspace was renamed.
		it("Then the sidebar no longer links to this machine's orc-notes", () => {
			const sidebar = screen.getByRole('navigation', { name: /workspaces/i });
			const hrefs = [...sidebar.querySelectorAll('a')].map((a) => a.getAttribute('href'));
			expect(hrefs).not.toContain('/w/orc-notes');
		});

		it('Then Waiting on you names renamed-notes', () => {
			expect(screen.getByRole('main').textContent).toContain('renamed-notes');
		});
	});

	describe('When a command names orc-notes after the rename', () => {
		beforeEach(async () => {
			restore = renameFixtureWorkspace('orc-notes', 'renamed-notes');
			await api.workspace('orc-notes').catch(() => null);
			await settle();
		});

		it("Then the root layout's follower says the workspace is now renamed-notes", () => {
			expect(toasts.items.map((toast) => toast.text)).toContain(
				'The workspace orc-notes is now renamed-notes.'
			);
		});
	});
});
