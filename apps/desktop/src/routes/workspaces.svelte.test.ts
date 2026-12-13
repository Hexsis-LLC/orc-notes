import { cleanup, render, screen, within } from '@testing-library/svelte';
import { flushSync } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { MachinePlace, WorkspaceCard } from '$lib/api';
import { clearMocks, mockBackend } from '$lib/api/testing';
import { setHarnesses } from '$lib/format/harness.svelte';
import { movedNotice } from '$lib/prefs/preferences.svelte';
import { summary } from '$lib/testing/entries';
import Page from './+page.svelte';

const minutesAgo = (m: number) => new Date(Date.now() - m * 60_000).toISOString();

/** A machine that isn't connected: this one, with no name. */
const alone = (workspace: string, path: string | null): MachinePlace => ({
	machine: { id: null, name: null, slot: null },
	this: true,
	home: true,
	relation: 'home',
	status: null,
	last_seen: null,
	workspace,
	location: path ? { path, kind: 'repository' } : null
});

const card = (name: string, extra: Partial<WorkspaceCard>): WorkspaceCard => ({
	name,
	repo_root: `~/dev/${name}`,
	created_at: minutesAgo(10_000),
	last_activity_at: minutesAgo(60),
	open_sessions: 0,
	waiting_on_human: 0,
	reference: `orcnotes://${name}`,
	location: { path: `~/dev/${name}`, kind: 'repository' },
	machines: [alone(name, `~/dev/${name}`)],
	former_names: [],
	...extra
});

/** A row for the connected machine `name`, which holds `workspace` at `path`. */
const on = (
	name: string,
	workspace: string,
	path: string | null,
	extra: Partial<MachinePlace> = {}
): MachinePlace => ({
	machine: { id: `id-${name}`, name, slot: 1 },
	this: false,
	home: false,
	relation: 'same_repository',
	status: 'live',
	last_seen: minutesAgo(0),
	workspace,
	location: path ? { path, kind: 'repository' } : null,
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
					card('reading-list', {
						repo_root: null,
						location: { path: '~/Documents/reading-list', kind: 'folder' },
						last_activity_at: minutesAgo(3000)
					})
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

		it('Then a workspace outside any repository shows its folder', () => {
			expect(within(cardFor('reading-list')).getByText(/~\/Documents\/reading-list/)).toBeTruthy();
		});

		it("Then a folder's path is named as a folder", () => {
			expect(within(cardFor('reading-list')).getByText('Folder at')).toBeTruthy();
		});

		it("Then a card on a machine that isn't connected names no machine", () => {
			expect(within(cardFor('orc-notes')).queryByText(/^On /)).toBeNull();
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

describe('Given a named workspace whose folder no agent has recorded yet', () => {
	beforeEach(async () => {
		mockBackend({
			workspaces: () => ({
				workspaces: [
					card('security-pack', {
						repo_root: null,
						location: null,
						machines: [alone('security-pack', null)]
					})
				]
			}),
			waiting_on_you: () => ({ total: 0, workspaces: [] })
		});
		render(Page);
		await settle();
	});

	afterEach(() => clearMocks());

	it('Then its card says the folder is not recorded yet', () => {
		expect(within(cardFor('security-pack')).getByText('Folder not recorded yet')).toBeTruthy();
	});
});

describe('Given a connected machine whose workspace is on two other machines', () => {
	const mac: MachinePlace = {
		...on('MacBook Pro', 'orc-notes', '~/dev/orc-notes'),
		this: true,
		home: true,
		relation: 'home',
		status: null,
		last_seen: null
	};

	beforeEach(async () => {
		mockBackend({
			workspaces: () => ({
				workspaces: [
					card('orc-notes', {
						machines: [
							mac,
							on('Build box', 'orc-notes', null, { status: 'seen', last_seen: minutesAgo(190) }),
							on('Omarchy', 'orc-notes-arch', '~/code/orc-notes')
						]
					}),
					card('skills', { machines: [{ ...mac, workspace: 'skills' }] })
				]
			}),
			waiting_on_you: () => ({ total: 0, workspaces: [] })
		});
		render(Page);
		await settle();
	});

	afterEach(() => clearMocks());

	describe('When the workspace list renders', () => {
		it('Then the card names how many machines it is on, collapsed', () => {
			const toggle = within(cardFor('orc-notes')).getByRole('button', { name: /On 3 machines/ });

			expect(toggle.getAttribute('aria-expanded')).toBe('false');
		});

		it('Then the collapsed list of machines is hidden', () => {
			expect(within(cardFor('orc-notes')).queryByRole('list')).toBeNull();
		});

		it('Then a workspace on this machine alone says so', () => {
			expect(within(cardFor('skills')).getByText('On MacBook Pro only')).toBeTruthy();
		});
	});

	describe('When its machines are expanded', () => {
		beforeEach(async () => {
			within(cardFor('orc-notes'))
				.getByRole('button', { name: /On 3 machines/ })
				.click();
			await settle();
		});

		it('Then this machine comes first, marked as this machine', () => {
			const first = within(cardFor('orc-notes')).getAllByRole('listitem')[0];

			expect(first.textContent).toContain('This machine');
		});

		it("Then another machine's row shows its path", () => {
			const rows = within(cardFor('orc-notes')).getAllByRole('listitem');

			expect(rows[2].textContent).toContain('~/code/orc-notes');
		});

		it("Then a machine that hasn't sent its path says so", () => {
			const rows = within(cardFor('orc-notes')).getAllByRole('listitem');

			expect(rows[1].textContent).toContain('Not received yet');
		});

		it('Then a machine whose workspace has another name names it', () => {
			const rows = within(cardFor('orc-notes')).getAllByRole('listitem');

			expect(rows[2].textContent).toContain('as orc-notes-arch');
		});

		it("Then a machine's status shows", () => {
			const rows = within(cardFor('orc-notes')).getAllByRole('listitem');

			expect(rows[2].textContent).toContain('Live');
		});

		// sync-service FR-030: the row opens that machine's workspace, not the
		// Other machines page.
		it("Then another machine's row opens its workspace there", () => {
			const rows = within(cardFor('orc-notes')).getAllByRole('listitem');

			expect(within(rows[2]).getByRole('link', { name: 'Omarchy' }).getAttribute('href')).toBe(
				'/m/id-Omarchy/w/orc-notes-arch'
			);
		});

		it("Then the card's own machine's row isn't a link", () => {
			const rows = within(cardFor('orc-notes')).getAllByRole('listitem');

			expect(within(rows[0]).queryByRole('link')).toBeNull();
		});
	});
});

describe('Given a connected machine whose workspace has two clones on one other machine', () => {
	beforeEach(async () => {
		const mac: MachinePlace = {
			...on('MacBook Pro', 'orc-notes', '~/dev/orc-notes'),
			this: true,
			home: true,
			relation: 'home',
			status: null,
			last_seen: null
		};
		mockBackend({
			workspaces: () => ({
				workspaces: [
					card('orc-notes', {
						machines: [
							mac,
							on('Omarchy', 'orc-notes', '~/code/orc-notes'),
							on('Omarchy', 'orc-notes-2', '~/code/orc-notes-2')
						]
					})
				]
			}),
			waiting_on_you: () => ({ total: 0, workspaces: [] })
		});
		render(Page);
		await settle();
	});

	afterEach(() => clearMocks());

	it('Then the card counts each machine once', () => {
		expect(
			within(cardFor('orc-notes')).getByRole('button', { name: /On 2 machines/ })
		).toBeTruthy();
	});

	it('Then the card names each machine once', () => {
		const toggle = within(cardFor('orc-notes')).getByRole('button', { name: /On 2 machines/ });

		expect(toggle.textContent?.match(/Omarchy/g)?.length).toBe(1);
	});

	describe('When its machines are expanded', () => {
		beforeEach(async () => {
			within(cardFor('orc-notes'))
				.getByRole('button', { name: /On 2 machines/ })
				.click();
			await settle();
		});

		it('Then each workspace keeps its own row', () => {
			expect(within(cardFor('orc-notes')).getAllByRole('listitem')).toHaveLength(3);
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

describe("Given this machine's ai-share and the Mac's, read from its copy", () => {
	const mac = { id: 'id-mac', name: 'mac' };
	// One moment for both, so the queue's order rests on its tie-break, never
	// on the clock ticking between two fixtures.
	const at = minutesAgo(5);
	const asked = (title: string) =>
		summary('e1', {
			title,
			status: 'needs-human',
			status_group: 'waiting',
			needs_human: true,
			session: 'lead',
			updated_at: at
		});

	beforeEach(async () => {
		mockBackend({
			workspaces: () => ({
				workspaces: [
					card('ai-share', { machine: { id: 'id-pc', name: 'pc' }, read_only: false }),
					card('ai-share', {
						machine: mac,
						read_only: true,
						open_sessions: 1,
						sessions: [{ name: 'lead', harness: 't3-code', machine: mac }]
					})
				]
			}),
			// Each has an e1 waiting on you (sync-service FR-030).
			waiting_on_you: () => ({
				total: 2,
				workspaces: [
					{
						workspace: 'ai-share',
						entries: [asked('Ask here')],
						machine: { id: 'id-pc', name: 'pc' },
						read_only: false
					},
					{
						workspace: 'ai-share',
						entries: [asked('Ask on the Mac')],
						machine: mac,
						read_only: true
					}
				]
			}),
			data_move_record: () => null
		});
		render(Page);
		await settle();
	});

	afterEach(() => {
		cleanup();
		clearMocks();
	});

	const links = () =>
		screen.getAllByRole('link', { name: 'ai-share' }).map((link) => link.getAttribute('href'));

	it("Then this machine's card opens its own workspace", () => {
		expect(links()).toContain('/w/ai-share');
	});

	it("Then the Mac's card opens the Mac's copy", () => {
		expect(links()).toContain('/m/id-mac/w/ai-share');
	});

	it("Then the Mac's card says it's the Mac's, read-only", () => {
		expect(screen.getByText("mac's workspace", { exact: false })).toBeTruthy();
	});

	it("Then the Mac's card's session links to its Overview on the Mac's copy", () => {
		expect(screen.getByRole('link', { name: 'lead' }).getAttribute('href')).toBe(
			'/m/id-mac/w/ai-share/session/lead/overview'
		);
	});

	it("Then the session's link sits inside no other link", () => {
		expect(screen.getByRole('link', { name: 'lead' }).parentElement?.closest('a')).toBeNull();
	});

	it("Then the Mac's card names its open session's harness by its display name", () => {
		expect(screen.getByRole('link', { name: 'lead' }).closest('.session')?.textContent).toContain(
			'T3 Code'
		);
	});

	// sync-service FR-030: both are identified, this machine's as This machine.
	it("Then this machine's card says it's this machine's", () => {
		const cards = screen.getAllByRole('heading', { level: 2, name: 'ai-share' });
		const own = cards
			.map((h) => h.closest('article')!)
			.find((c) => !c.textContent!.includes('Read-only'))!;

		expect(own.textContent).toContain('This machine');
	});

	it("Then the queue lists both entries, each opening its own machine's", () => {
		const queue = screen.getByRole('region', { name: /Waiting on you/ });
		const hrefs = within(queue)
			.getAllByRole('link')
			.map((link) => link.getAttribute('href'))
			.filter((href) => href?.includes('/entry/'));

		expect(hrefs).toEqual(['/w/ai-share/entry/e1', '/m/id-mac/w/ai-share/entry/e1']);
	});

	it("Then the Mac's entry in the queue names the Mac", () => {
		const queue = screen.getByRole('region', { name: /Waiting on you/ });

		expect(within(queue).getByRole('link', { name: /Ask on the Mac/ }).textContent).toContain(
			'mac'
		);
	});
});

describe("Given entries waiting on you from the Mac and from this machine, at the same moment, the Mac's first", () => {
	const mac = { id: 'id-mac', name: 'mac' };
	const at = minutesAgo(5);
	const asked = (id: string, title: string) =>
		summary(id, {
			title,
			status: 'needs-human',
			status_group: 'waiting',
			needs_human: true,
			session: 'lead',
			updated_at: at
		});

	beforeEach(async () => {
		mockBackend({
			workspaces: () => ({
				workspaces: [
					card('ai-share', { machine: { id: 'id-pc', name: 'pc' }, read_only: false }),
					card('ai-share', { machine: mac, read_only: true })
				]
			}),
			waiting_on_you: () => ({
				total: 2,
				workspaces: [
					{
						workspace: 'ai-share',
						entries: [asked('e1', 'Ask on the Mac')],
						machine: mac,
						read_only: true
					},
					{
						workspace: 'ai-share',
						entries: [asked('e2', 'Ask here')],
						machine: { id: 'id-pc', name: 'pc' },
						read_only: false
					}
				]
			}),
			data_move_record: () => null
		});
		render(Page);
		await settle();
	});

	afterEach(() => {
		cleanup();
		clearMocks();
	});

	it("Then the queue lists this machine's entry first", () => {
		const queue = screen.getByRole('region', { name: /Waiting on you/ });
		const hrefs = within(queue)
			.getAllByRole('link')
			.map((link) => link.getAttribute('href'))
			.filter((href) => href?.includes('/entry/'));

		expect(hrefs[0]).toBe('/w/ai-share/entry/e2');
	});
});

describe("Given another machine's workspace from a paused connection, with no places", () => {
	beforeEach(async () => {
		mockBackend({
			workspaces: () => ({
				workspaces: [
					card('ai-share', {
						machine: { id: 'id-mac', name: 'mac' },
						read_only: true,
						location: null,
						machines: []
					})
				]
			}),
			waiting_on_you: () => ({ total: 0, workspaces: [] }),
			data_move_record: () => null
		});
		render(Page);
		await settle();
	});

	afterEach(() => {
		cleanup();
		clearMocks();
	});

	it('Then its card shows, naming its machine', () => {
		expect(cardFor('ai-share').textContent).toContain("mac's workspace");
	});

	it('Then its card names no machines it is on', () => {
		expect(within(cardFor('ai-share')).queryByRole('button', { name: /On \d/ })).toBeNull();
	});
});

describe('Given a workspace with an open session in the registered harness Pi', () => {
	beforeEach(async () => {
		setHarnesses([{ id: 'pi', name: 'Pi', built_in: false, machine: null }]);
		mockBackend({
			workspaces: () => ({
				workspaces: [
					card('ai-share', {
						open_sessions: 1,
						sessions: [{ name: 'lead', harness: 'pi', machine: null }]
					})
				]
			}),
			waiting_on_you: () => ({ total: 0, workspaces: [] }),
			data_move_record: () => null
		});
		render(Page);
		await settle();
	});

	afterEach(() => {
		cleanup();
		clearMocks();
		setHarnesses([]);
	});

	it('When the workspaces show, then its card names the harness by its display name', () => {
		expect(screen.getByRole('link', { name: 'lead' }).closest('.session')?.textContent).toContain(
			'Pi'
		);
	});
});
