import { cleanup, render, screen, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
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
			key: 'acme-shop',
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
			key: 'acme-shop',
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

describe("Given the header of Omarchy's acme-shop, on the session lead's Overview", () => {
	const omarchy = '0193a1b2-0000-7000-8000-00000000000b';
	const onOmarchy = new Set([`/m/${omarchy}/w/acme-shop`]);

	beforeEach(() => {
		render(WorkspaceHeader, {
			workspace,
			key: `acme-shop@${omarchy}`,
			sessions,
			current: 'overview',
			params: new URLSearchParams(),
			session: 'lead'
		});
	});

	it("Then its title is the workspace's plain name", () => {
		expect(screen.getByRole('heading', { level: 1 }).textContent).toBe('acme-shop');
	});

	it("Then every tab opens Omarchy's workspace", () => {
		expect(workspacesOf(screen.getByRole('navigation', { name: 'Views' }))).toEqual(onOmarchy);
	});

	it("When its View menu opens, then every link in it opens Omarchy's workspace", async () => {
		// The View menu shows only in a narrow header, so it is hidden here.
		await userEvent.click(screen.getByRole('button', { name: 'View: Overview', hidden: true }));

		expect(workspacesOf(document.getElementById('views-panel')!)).toEqual(onOmarchy);
	});

	it("When its sessions menu opens, then every link in it opens Omarchy's workspace", async () => {
		await userEvent.click(screen.getByRole('button', { name: /1 open/ }));

		expect(workspacesOf(document.getElementById('sessions-panel')!)).toEqual(onOmarchy);
	});
});

/** The workspaces an element's links open: each path up to the workspace's name. */
function workspacesOf(element: HTMLElement): Set<string | undefined> {
	return new Set(
		within(element)
			.getAllByRole('link', { hidden: true })
			.map((link) => link.getAttribute('href')?.match(/^(?:\/m\/[^/]+)?\/w\/[^/?]+/)?.[0])
	);
}
