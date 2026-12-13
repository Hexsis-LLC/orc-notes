// A fresh install, before any CLI command has created the database (issue
// #214): the pages that read no work open, and the no-database screen
// stands in only for the pages that read it.
import { render, screen } from '@testing-library/svelte';
import type { Component } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { installFixtures, setFixtureDatabase } from '$lib/api/fixtures/index';
import { clearMocks } from '$lib/api/testing';
import { settle } from '$lib/testing/entries';
import { views, type View } from '$lib/testing/views';
import ViewHarness from './ViewHarness.svelte';

const state = vi.hoisted(() => ({
	route: '/',
	url: new URL('http://app/'),
	params: {} as Record<string, string>
}));
vi.mock('$app/state', () => ({
	page: {
		get params() {
			return state.params;
		},
		get url() {
			return state.url;
		},
		get route() {
			return { id: state.route };
		},
		state: {}
	}
}));
vi.mock('$app/navigation', () => ({
	goto: vi.fn(),
	afterNavigate: vi.fn(),
	onNavigate: vi.fn(),
	beforeNavigate: vi.fn(),
	replaceState: vi.fn()
}));
vi.mock('@tauri-apps/plugin-opener', () => ({ openUrl: vi.fn() }));

/** The pages that read no work, each with the heading it opens on. */
const opening: Record<string, string> = {
	'/add-project': 'Add a project',
	'/about': 'Settings'
};

const noDatabase = () => screen.queryByRole('heading', { name: 'No Orc Notes database yet' });

async function open(view: View) {
	state.route = view.route;
	state.url = new URL(`http://app${view.url}`);
	state.params = view.params;
	const View: Component = (await view.load()).default;
	render(ViewHarness, { view: View, inWorkspace: view.route.startsWith('/w/') });
	await settle();
}

describe('Given no database', () => {
	beforeEach(() => {
		setFixtureDatabase('missing');
		installFixtures();
	});

	afterEach(() => {
		clearMocks();
		setFixtureDatabase('ready');
	});

	describe.each(views.filter((view) => view.route in opening))('When $name opens', (view) => {
		beforeEach(() => open(view));

		it('Then it shows its own page', () => {
			expect(screen.getByRole('heading', { level: 1, name: opening[view.route] })).toBeTruthy();
		});

		it('Then the no-database screen doesn’t stand in for it', () => {
			expect(noDatabase()).toBeNull();
		});

		// Nothing is waiting yet: there's no database to read it from.
		it('Then the sidebar doesn’t say what’s waiting on you couldn’t be read', () => {
			expect(screen.queryByText(/couldn't read what's waiting on you/)).toBeNull();
		});
	});

	describe.each(views.filter((view) => !(view.route in opening)))('When $name opens', (view) => {
		beforeEach(() => open(view));

		it('Then the no-database screen stands in for it', () => {
			expect(noDatabase()).toBeTruthy();
		});
	});

	describe('When Settings opens', () => {
		beforeEach(() => open(views.find((view) => view.route === '/about')!));

		it('Then Sync offers to connect this machine', () => {
			expect(screen.getByRole('textbox', { name: 'Service address' })).toBeTruthy();
		});

		it('Then Workspaces says there are none yet', () => {
			expect(screen.getByText('No workspaces yet.')).toBeTruthy();
		});
	});
});
