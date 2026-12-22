// A workspace this machine shares with other machines opens as its own
// (sync-service FR-042): the views name the machines it's shared with, say
// which machine another machine's session runs on, and mark a version whose
// number isn't final. Over the sample data, whose orc-notes is shared with
// Omarchy and the Build box; Omarchy's session there is arch-release.
import { render, screen, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { flushSync, type Component } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { installFixtures, setFixtureShared } from '$lib/api/fixtures/index';
import { clearMocks } from '$lib/api/testing';
import { settle } from '$lib/testing/entries';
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
	beforeNavigate: vi.fn()
}));

type Load = () => Promise<{ default: Component }>;

/** Opens a view of orc-notes at `path` in the whole window. */
async function open(route: string, path: string, params: Record<string, string>, load: Load) {
	state.route = `/w/[workspace]/${route}`;
	state.url = new URL(`http://app/w/orc-notes/${path}`);
	state.params = { workspace: 'orc-notes', ...params };
	render(ViewHarness, { view: (await load()).default, inWorkspace: true });
	await settle();
	flushSync();
}

const openList = () => open('list', 'list', {}, () => import('./w/[workspace]/list/+page.svelte'));
const openEntry = (entry: string) =>
	open(
		'entry/[entry]',
		`entry/${entry}`,
		{ entry },
		() => import('./w/[workspace]/entry/[entry]/+page.svelte')
	);
const openVersion = (entry: string, n: string) =>
	open(
		'entry/[entry]/version/[n]',
		`entry/${entry}/version/${n}`,
		{ entry, n },
		() => import('./w/[workspace]/entry/[entry]/version/[n]/+page.svelte')
	);

/** An element's text with its whitespace collapsed. */
const text = (element: Element | null | undefined) =>
	(element?.textContent ?? '').replace(/\s+/g, ' ').trim();
const rowOf = (title: string | RegExp) => screen.getByRole('link', { name: title }).closest('li');

describe('Given orc-notes shared with Omarchy and the Build box', () => {
	beforeEach(() => {
		setFixtureShared('yes');
		installFixtures();
	});

	afterEach(() => {
		clearMocks();
		setFixtureShared('no');
	});

	describe('When its list opens', () => {
		beforeEach(openList);

		it('Then no bar says it is read-only', () => {
			expect(screen.queryByRole('note')).toBeNull();
		});

		it('Then the header names the machines it is shared with', () => {
			expect(screen.getByText('Shared with Omarchy and Build box')).toBeTruthy();
		});

		it("Then an entry in Omarchy's session names Omarchy", () => {
			expect(text(rowOf('Check the release on Arch Linux'))).toContain('arch-release on Omarchy');
		});

		it("Then an entry in this machine's session names no machine", () => {
			expect(text(rowOf('Strict CLI track'))).not.toContain(' on MacBook Pro');
		});

		it("Then the session filter offers Omarchy's session with its machine", () => {
			const sessions = screen.getByRole('combobox', { name: /Session/ });

			expect(
				within(sessions)
					.getAllByRole('option')
					.map((option) => text(option))
			).toContain('arch-release on Omarchy');
		});
	});

	describe('When its sessions menu opens', () => {
		beforeEach(async () => {
			await openList();
			await userEvent.click(screen.getByRole('button', { name: /all sessions/i }));
		});

		it("Then Omarchy's session names Omarchy", () => {
			const row = screen.getByRole('link', { name: /arch-release.*unfinished/ });

			expect(text(row)).toContain('on Omarchy');
		});

		it("Then this machine's session names no machine", () => {
			const row = screen.getByRole('link', { name: /orchestrator.*unfinished/ });

			expect(text(row)).not.toContain('on MacBook Pro');
		});
	});

	it("When its Kanban opens, then the card of Omarchy's entry names Omarchy", async () => {
		await open('kanban', 'kanban', {}, () => import('./w/[workspace]/kanban/+page.svelte'));

		expect(text(rowOf(/Check the release on Arch Linux/))).toContain('arch-release on Omarchy');
	});

	it("When its map opens, then Omarchy's session heads its lane with its machine", async () => {
		await open('map', 'map', {}, () => import('./w/[workspace]/map/+page.svelte'));

		const heads = screen.getAllByRole('heading', { level: 2 }).map((heading) => text(heading));

		expect(heads).toContain('arch-release on Omarchy');
	});

	it("When the map of Omarchy's session opens, then its heading names Omarchy", async () => {
		await open(
			'map/session/[session]',
			'map/session/arch-release',
			{ session: 'arch-release' },
			() => import('./w/[workspace]/map/session/[session]/+page.svelte')
		);

		const heads = screen.getAllByRole('heading', { level: 2 }).map((heading) => text(heading));

		expect(heads).toContain('arch-release on Omarchy');
	});

	it("When the log of Omarchy's session opens, then its heading names Omarchy", async () => {
		await open(
			'session/[session]/log',
			'session/arch-release/log',
			{ session: 'arch-release' },
			() => import('./w/[workspace]/session/[session]/log/+page.svelte')
		);

		const heads = screen.getAllByRole('heading', { level: 2 }).map((heading) => text(heading));

		expect(heads).toContain('arch-release log on Omarchy');
	});

	describe('When its activity opens', () => {
		beforeEach(() =>
			open('activity', 'activity', {}, () => import('./w/[workspace]/activity/+page.svelte'))
		);

		it("Then a change in Omarchy's session names Omarchy", () => {
			const row = screen.getByRole('link', { name: /Check the release on Arch Linux/ });

			expect(text(row.closest('li'))).toContain('arch-release on Omarchy');
		});

		it('Then a change whose version is not final is marked', () => {
			const row = screen.getByRole('link', { name: /Switch my own orcnotes install/ });

			expect(text(row.closest('li'))).toContain('Not final');
		});

		it('Then a change whose version is final is not marked', () => {
			const row = screen.getByRole('link', { name: /Check the release on Arch Linux/ });

			expect(text(row.closest('li'))).not.toContain('Not final');
		});
	});

	describe("When Omarchy's entry opens", () => {
		beforeEach(() => openEntry('e34'));

		it('Then its session names Omarchy', () => {
			const details = screen.getByRole('complementary', { name: 'Entry details' });
			const session = within(details).getByText('Session').parentElement;

			expect(text(session)).toContain('arch-release on Omarchy');
		});

		it('Then its human note says to answer on Omarchy', () => {
			expect(text(screen.getByText(/Answer in the agent's chat/))).toContain(
				'for session arch-release in Codex on Omarchy.'
			);
		});

		it('Then its version names Omarchy', () => {
			const version = screen.getByRole('link', { name: 'v1' }).closest('li');

			expect(text(version)).toContain('arch-release on Omarchy');
		});
	});

	describe("When this machine's entry opens, its second version not final", () => {
		beforeEach(() => openEntry('e30'));

		it('Then its second version is marked', () => {
			expect(text(screen.getByRole('link', { name: 'v2' }).closest('li'))).toContain('Not final');
		});

		it('Then its first version is not marked', () => {
			expect(text(screen.getByRole('link', { name: 'v1' }).closest('li'))).not.toContain(
				'Not final'
			);
		});
	});

	it('When a version that is not final opens, then it says why its number can change', async () => {
		await openVersion('e30', '2');

		expect(screen.getByText(/Not final: its number can still change/)).toBeTruthy();
	});

	it('When a final version opens, then nothing says its number can change', async () => {
		await openVersion('e30', '1');

		expect(screen.queryByText(/Not final/)).toBeNull();
	});

	it('When a comparison opens, then the versions it offers mark the one not final', async () => {
		await open(
			'entry/[entry]/compare/[range]',
			'entry/e30/compare/1..2',
			{ entry: 'e30', range: '1..2' },
			() => import('./w/[workspace]/entry/[entry]/compare/[range]/+page.svelte')
		);

		expect(
			within(screen.getByRole('combobox', { name: 'to' }))
				.getAllByRole('option')
				.map((option) => text(option))
		).toEqual(['v1', 'v2 (not final)']);
	});

	it("When the Overview of Omarchy's session opens, then it doesn't call Omarchy this machine", async () => {
		await open(
			'session/[session]/overview',
			'session/arch-release/overview',
			{ session: 'arch-release' },
			() => import('./w/[workspace]/session/[session]/overview/+page.svelte')
		);

		const machine = within(screen.getByRole('region', { name: 'Basics' })).getByText('Machine');

		expect(text(machine.nextElementSibling)).toBe('Omarchy');
	});

	it("When the Overview of this machine's session opens, then it says This machine", async () => {
		await open(
			'session/[session]/overview',
			'session/orchestrator/overview',
			{ session: 'orchestrator' },
			() => import('./w/[workspace]/session/[session]/overview/+page.svelte')
		);

		const machine = within(screen.getByRole('region', { name: 'Basics' })).getByText('Machine');

		expect(text(machine.nextElementSibling)).toBe('MacBook Pro This machine');
	});
});

describe('Given orc-notes shared with Omarchy and the Build box, on the screens across workspaces', () => {
	beforeEach(() => {
		setFixtureShared('yes');
		installFixtures();
	});

	afterEach(() => {
		clearMocks();
		setFixtureShared('no');
	});

	/** Opens a screen outside any workspace. */
	async function openScreen(route: string, load: Load) {
		state.route = route;
		state.url = new URL(`http://app${route}`);
		state.params = {};
		render(ViewHarness, { view: (await load()).default, inWorkspace: false });
		await settle();
		flushSync();
	}

	describe('When the workspaces list opens', () => {
		beforeEach(() => openScreen('/', () => import('./+page.svelte')));

		/** This machine's orc-notes card. */
		const card = () => {
			const main = within(screen.getByRole('region', { name: 'Workspaces' }));
			return main
				.getAllByRole('link', { name: 'orc-notes' })
				.find((link) => link.getAttribute('href') === '/w/orc-notes')!
				.closest('article') as HTMLElement;
		};

		it('Then its card names the machines it is shared with', () => {
			expect(text(card())).toContain('Shared with Omarchy and Build box');
		});

		it("Then its card names the machine of Omarchy's session", () => {
			expect(text(card())).toContain('arch-release Codex on Omarchy');
		});

		it("Then an entry waiting in Omarchy's session names Omarchy", () => {
			const queue = within(screen.getByRole('region', { name: /Waiting on you/ }));
			const item = queue.getByRole('link', { name: /Decide whether Arch gets a CLI-only package/ });

			expect(text(item)).toContain('orc-notes · Omarchy');
		});

		describe('When its machines are expanded', () => {
			beforeEach(async () => {
				await userEvent.click(within(card()).getByRole('button', { name: /On 3 machines/ }));
			});

			it('Then a machine that shares it says so, with no link to a copy', () => {
				const row = within(card()).getByText('Build box', { selector: 'li *' }).closest('li')!;

				expect({
					says: text(row).includes('Shares this workspace'),
					links: within(row).queryAllByRole('link').length
				}).toEqual({ says: true, links: 0 });
			});

			it("Then Omarchy's separate workspace for the same repository says it is its own", () => {
				const separate = within(card())
					.getAllByRole('listitem')
					.filter((row) => within(row).queryByRole('link', { name: 'Omarchy' }));

				expect(separate.map((row) => text(row).includes('Its own workspace'))).toEqual([true]);
			});
		});
	});

	describe('When Waiting on you opens', () => {
		beforeEach(() => openScreen('/waiting', () => import('./waiting/+page.svelte')));

		const item = () =>
			screen.getByRole('article', { name: 'Decide whether Arch gets a CLI-only package' });

		it("Then the entry in Omarchy's session names Omarchy", () => {
			expect(text(item())).toContain('asked · arch-release on Omarchy');
		});

		it('Then its human note says to answer on Omarchy', () => {
			expect(text(item())).toContain('for session arch-release in Codex on Omarchy.');
		});
	});
});

describe('Given orc-notes shared with no machine', () => {
	beforeEach(() => installFixtures());
	afterEach(() => clearMocks());

	it('When its list opens, then nothing says it is shared', async () => {
		await openList();

		expect(screen.queryByText(/Shared with/)).toBeNull();
	});
});
