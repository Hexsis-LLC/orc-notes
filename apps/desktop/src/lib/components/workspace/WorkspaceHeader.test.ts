import { cleanup, render, screen, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, describe, expect, it } from 'vitest';
import type { Session, Workspace } from '$lib/api';
import WorkspaceHeader from './WorkspaceHeader.svelte';

const workspace: Workspace = {
	name: 'acme-shop',
	repo_root: '~/src/acme-shop',
	created_at: '2026-12-01T10:00:00.000Z',
	last_activity_at: '2026-12-12T10:00:00.000Z'
};

const sessions: Session[] = [
	{
		name: 'lead',
		harness: 't3-code',
		state: 'open',
		created_at: '2026-12-10T10:00:00.000Z',
		last_activity_at: '2026-12-12T10:00:00.000Z',
		closed_at: null,
		unfinished_count: 6,
		fog_count: 3
	}
];

const tabs = () =>
	within(screen.getByRole('navigation', { name: 'Views' }))
		.getAllByRole('link')
		.map((link) => link.textContent?.trim());

afterEach(() => cleanup());

describe('Given a workspace header with no session chosen', () => {
	it('When it renders, then its tabs are List, Map, Kanban, Activity and Instructions', () => {
		render(WorkspaceHeader, {
			workspace,
			sessions,
			current: 'list',
			params: new URLSearchParams(),
			session: null
		});

		expect(tabs()).toEqual(['List', 'Map', 'Kanban', 'Activity', 'Instructions']);
	});
});

describe("Given a workspace header on the session lead's Overview", () => {
	const show = () =>
		render(WorkspaceHeader, {
			workspace,
			sessions,
			current: 'overview',
			params: new URLSearchParams(),
			session: 'lead'
		});

	it('When it renders, then Overview is the first tab and Log the last', () => {
		show();

		expect(tabs()).toEqual([
			'Overview',
			'List',
			'Map',
			'Kanban',
			'Activity',
			'Instructions',
			'Log'
		]);
	});

	it("When it renders, then the Overview tab links to lead's Overview and is current", () => {
		show();

		const overview = within(screen.getByRole('navigation', { name: 'Views' })).getByRole('link', {
			name: 'Overview'
		});
		expect([overview.getAttribute('href'), overview.getAttribute('aria-current')]).toEqual([
			'/w/acme-shop/session/lead/overview',
			'page'
		]);
	});

	it('When its View menu opens, then it lists Overview first and Log last', async () => {
		show();

		// The View menu shows only in a narrow header, so it is hidden here.
		await userEvent.click(screen.getByRole('button', { name: 'View: Overview', hidden: true }));

		const listed = within(document.getElementById('views-panel')!)
			.getAllByRole('link', { hidden: true })
			.map((link) => link.textContent?.trim());
		expect([listed[0], listed.at(-1)]).toEqual(['Overview', 'Log']);
	});
});
