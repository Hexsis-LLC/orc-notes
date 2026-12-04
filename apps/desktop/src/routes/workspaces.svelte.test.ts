import { cleanup, render, screen, within } from '@testing-library/svelte';
import { flushSync } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { WorkspaceCard } from '$lib/api';
import { clearMocks, mockBackend } from '$lib/api/testing';
import { movedNotice } from '$lib/prefs/preferences.svelte';
import Page from './+page.svelte';

const minutesAgo = (m: number) => new Date(Date.now() - m * 60_000).toISOString();

const card = (name: string, extra: Partial<WorkspaceCard>): WorkspaceCard => ({
	name,
	repo_root: `~/dev/${name}`,
	created_at: minutesAgo(10_000),
	last_activity_at: minutesAgo(60),
	open_sessions: 0,
	waiting_on_human: 0,
	reference: `orcnotes://${name}`,
	former_names: [],
	...extra
});

async function settle(): Promise<void> {
	for (let i = 0; i < 5; i++) await new Promise((resolve) => setTimeout(resolve, 0));
	flushSync();
}

const cardFor = (name: string) =>
	screen.getByRole('heading', { level: 2, name }).closest('article') as HTMLElement;

describe('Given three workspaces with different activity, sessions, and entries waiting', () => {
	beforeEach(async () => {
		// The backend returns them most recently active first (FR-004).
		mockBackend({
			workspaces: () => ({
				workspaces: [
					card('orc-notes', {
						last_activity_at: minutesAgo(23),
						open_sessions: 1,
						waiting_on_human: 2
					}),
					card('skills', { last_activity_at: minutesAgo(90), open_sessions: 2 }),
					card('reading-list', { repo_root: null, last_activity_at: minutesAgo(3000) })
				]
			}),
			waiting_on_you: () => ({ total: 0, workspaces: [] })
		});
		render(Page);
		await settle();
	});

	afterEach(() => clearMocks());

	describe('When the workspace list renders', () => {
		it('Then the cards keep the most recently active first order', () => {
			const names = screen
				.getAllByRole('article')
				.map((card) => within(card).getByRole('heading', { level: 2 }).textContent?.trim());

			expect(names).toEqual(['orc-notes', 'skills', 'reading-list']);
		});

		it("Then a card shows its workspace's repository path", () => {
			expect(within(cardFor('orc-notes')).getByText('~/dev/orc-notes')).toBeTruthy();
		});

		it('Then a workspace outside any repository says it has none', () => {
			expect(within(cardFor('reading-list')).getByText('No repository')).toBeTruthy();
		});

		it('Then a card shows its last activity relative to now', () => {
			expect(within(cardFor('orc-notes')).getByText('23m ago')).toBeTruthy();
		});

		it('Then the last activity carries its exact time on hover', () => {
			expect(within(cardFor('orc-notes')).getByText('23m ago').getAttribute('title')).toBeTruthy();
		});

		it('Then a card shows its open sessions', () => {
			const metric = within(cardFor('skills')).getByText('Open sessions').parentElement!;

			expect(within(metric).getByRole('definition').textContent?.trim()).toBe('2');
		});

		it('Then a card shows the entries waiting on you', () => {
			const metric = within(cardFor('orc-notes')).getByText('Waiting on you').parentElement!;

			expect(within(metric).getByRole('definition').textContent?.trim()).toBe('2');
		});

		it('Then each card offers a copy link', () => {
			expect(
				within(cardFor('skills')).getByRole('button', { name: 'Copy link to skills' })
			).toBeTruthy();
		});
	});
});

describe('Given no workspaces', () => {
	beforeEach(async () => {
		mockBackend({
			workspaces: () => ({ workspaces: [] }),
			waiting_on_you: () => ({ total: 0, workspaces: [] })
		});
		render(Page);
		await settle();
	});

	afterEach(() => clearMocks());

	it('Then the list says how a workspace is created', () => {
		expect(screen.getByText(/orcnotes init/)).toBeTruthy();
	});
});

describe('Given data the move from OR Notes brought into a new folder', () => {
	const record = {
		from: '/home/Library/Application Support/com.exaby73.ornotes',
		to: '/home/Library/Application Support/com.hexsis.orcnotes',
		backup: '/home/Library/Application Support/com.exaby73.ornotes.backup-20261130',
		moved_at: '2026-11-30T10:00:00Z',
		version: '0.3.0'
	};

	beforeEach(async () => {
		localStorage.clear();
		movedNotice.dismissed = null;
		mockBackend({
			workspaces: () => ({ workspaces: [card('orc-notes', {})] }),
			waiting_on_you: () => ({ total: 0, workspaces: [] }),
			data_move_record: () => record
		});
		render(Page);
		await settle();
	});

	afterEach(() => {
		clearMocks();
		localStorage.clear();
	});

	describe('When the workspace list renders', () => {
		it('Then a notice says where the untouched original is kept', () => {
			expect(screen.getByRole('region', { name: /OR Notes data/ }).textContent).toContain(
				record.backup
			);
		});
	});

	describe('When the notice is dismissed', () => {
		beforeEach(async () => {
			screen.getByRole('button', { name: 'Dismiss' }).click();
			await settle();
		});

		it('Then it goes', () => {
			expect(screen.queryByRole('region', { name: /OR Notes data/ })).toBeNull();
		});

		// Its button goes with it, so focus moves first (review A).
		it('Then focus is on the Workspaces heading', () => {
			expect(document.activeElement).toBe(
				screen.getByRole('heading', { level: 1, name: 'Workspaces' })
			);
		});
	});

	// A restart loads every module afresh, so the notice stays gone only if
	// the dismissal was stored (review A).
	describe('When the notice is dismissed and the app starts again', () => {
		let cleanupRestarted: () => void;

		beforeEach(async () => {
			screen.getByRole('button', { name: 'Dismiss' }).click();
			await settle();
			cleanup();
			vi.resetModules();
			const restarted = await import('@testing-library/svelte');
			const { default: RestartedPage } = await import('./+page.svelte');
			cleanupRestarted = restarted.cleanup;
			restarted.render(RestartedPage);
			await settle();
		});

		afterEach(() => cleanupRestarted());

		it('Then the workspace list shows no notice', () => {
			expect(screen.queryByRole('region', { name: /OR Notes data/ })).toBeNull();
		});
	});
});
