// A workspace linked on three machines, in every view that joins its parts
// (sync-service FR-064, AC-058): this machine's, Omarchy's, and Build box's,
// whose copy stopped three days ago and which has a status only it has. Each
// holds its own e4 and e30.
import { fireEvent, render, screen, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import type { Component } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { installFixtures, setFixtureLinked } from '$lib/api/fixtures/index';
import { clearMocks } from '$lib/api/testing';
import { lastView } from '$lib/prefs/preferences.svelte';
import { settle } from '$lib/testing/entries';
import ViewHarness from './ViewHarness.svelte';
import Activity from './w/[workspace]/activity/+page.svelte';
import Entry from './w/[workspace]/entry/[entry]/+page.svelte';
import Home from './+page.svelte';
import Kanban from './w/[workspace]/kanban/+page.svelte';
import List from './w/[workspace]/list/+page.svelte';
import Map from './w/[workspace]/map/+page.svelte';
import Settings from './about/+page.svelte';
import Waiting from './waiting/+page.svelte';

const OMARCHY = '/m/0193a1b2-0000-7000-8000-00000000000b/w/orc-notes';
const BUILD_BOX = '/m/0193a1b2-0000-7000-8000-00000000000c/w/orc-notes';

const goto = vi.hoisted(() => vi.fn());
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
	goto,
	afterNavigate: vi.fn(),
	onNavigate: vi.fn(),
	beforeNavigate: vi.fn()
}));

async function show(view: Component, route: string, path = route, params = {}) {
	state.route = route;
	state.url = new URL(`http://app${path}`);
	state.params = params;
	render(ViewHarness, { view, inWorkspace: route.startsWith('/w/') });
	await settle();
}

const inShared = (view: Component, tab: string, search = '') =>
	show(view, `/w/[workspace]/${tab}`, `/w/orc-notes/${tab}${search}`, { workspace: 'orc-notes' });

/** Where each link in the main view with this text goes. */
const hrefs = (text: string | RegExp) =>
	screen
		.getAllByRole('link')
		.filter((link) =>
			typeof text === 'string'
				? link.textContent?.trim() === text
				: text.test(link.textContent ?? '')
		)
		.map((link) => link.getAttribute('href'));

const main = () => document.querySelector<HTMLElement>('[data-screen]') ?? document.body;
const placeOf = (text: string) =>
	within(main()).getAllByText(text)[0].closest<HTMLElement>('li, [data-place]')!;

/** What the copy buttons for each e30 are called, and what they should be. */
const copyNames = () =>
	[
		...new Set(
			within(main())
				.getAllByRole('button', { name: /^Copy link to e30/ })
				.map((button) => button.getAttribute('aria-label'))
		)
	].sort();
const E30_COPIES = [
	'Copy link to e30',
	'Copy link to e30 on Build box',
	'Copy link to e30 on Omarchy'
];

describe('Given a workspace linked on three machines', () => {
	beforeEach(() => {
		goto.mockReset();
		installFixtures();
		setFixtureLinked(3);
	});

	afterEach(() => {
		setFixtureLinked(0);
		clearMocks();
	});

	describe('When the workspaces open', () => {
		beforeEach(() => show(Home, '/'));

		it('Then the workspace has one card', () => {
			expect(within(main()).getAllByRole('heading', { name: 'orc-notes' })).toHaveLength(1);
		});

		it('Then its card says it is linked on 3 machines, and names them', () => {
			expect(
				within(main()).getByRole('button', { name: /^Linked on 3 machines/ }).textContent
			).toMatch(/MacBook Pro, Build box, Omarchy/);
		});

		it("Then another machine's open session opens on its machine", () => {
			expect(hrefs('orchestrator')).toContain(`${OMARCHY}/session/orchestrator/overview`);
		});

		it('Then the sidebar lists the workspace once', () => {
			const sidebar = screen.getByRole('navigation', { name: 'Workspaces' });
			expect(within(sidebar).getAllByText('orc-notes')).toHaveLength(1);
		});

		it("Then each machine's e30 has a copy button of its own name", () => {
			expect(copyNames()).toEqual(E30_COPIES);
		});
	});

	describe('When Waiting on you opens', () => {
		beforeEach(() => show(Waiting, '/waiting'));

		it('Then the workspace is one group', () => {
			expect(within(main()).getAllByRole('heading', { level: 2, name: /orc-notes/ })).toHaveLength(
				1
			);
		});

		it("Then another machine's entry names its machine and says it is read-only", () => {
			expect(placeOf('Which Linux desktops do we test on?').textContent).toContain(
				'On Omarchy, read-only'
			);
		});

		it("Then another machine's entry opens on its machine", () => {
			expect(hrefs('Which Linux desktops do we test on?')).toContain(`${OMARCHY}/entry/e30`);
		});

		it("Then each machine's note on its own e30 is named apart", () => {
			expect(
				within(main())
					.getAllByRole('region', { name: /^Note for you on orc-notes e30/ })
					.map((note) => note.getAttribute('aria-label'))
					.sort()
			).toEqual([
				'Note for you on orc-notes e30',
				'Note for you on orc-notes e30, on Build box',
				'Note for you on orc-notes e30, on Omarchy'
			]);
		});

		it("Then each machine's e30 has a copy button of its own name", () => {
			expect(copyNames()).toEqual(E30_COPIES);
		});
	});

	describe('When the list opens', () => {
		beforeEach(() => inShared(List, 'list'));

		it("Then each machine's e30 opens on its own machine", () => {
			const e30 = screen
				.getAllByRole('link')
				.map((link) => link.getAttribute('href'))
				.filter((href) => href?.endsWith('/entry/e30'));
			expect([...new Set(e30)].sort()).toEqual(
				[`${OMARCHY}/entry/e30`, `${BUILD_BOX}/entry/e30`, '/w/orc-notes/entry/e30'].sort()
			);
		});

		it("Then another machine's row names its machine and says it is read-only", () => {
			expect(placeOf('Write the desktop test plan').textContent).toContain('On Omarchy, read-only');
		});

		it("Then this machine's row names no machine", () => {
			expect(placeOf('Pick the desktop app design treatment').textContent).not.toContain(
				'read-only'
			);
		});

		it("Then each machine's e30 leads with its own note", () => {
			expect(
				['Pick the desktop app design treatment', 'Which Linux desktops do we test on?'].map(
					(title) => placeOf(title).querySelector('.leadline')?.textContent
				)
			).toEqual([
				expect.stringContaining('Pick one of the three designs.'),
				expect.stringContaining('A pick of one.')
			]);
		});

		it('Then a status only another machine has shows under its own name', () => {
			expect(placeOf('Cache the Linux release image').textContent).toContain('queued');
		});

		it("Then each machine's e30 has a copy button of its own name", () => {
			expect(copyNames()).toEqual(E30_COPIES);
		});

		it("Then the header says how old each other machine's part is", () => {
			const parts = screen.getByRole('list', { name: 'Linked machines' });
			expect(
				within(parts)
					.getAllByRole('listitem')
					.map((item) => item.textContent?.replace(/\s+/g, ' ').trim())
			).toEqual(['On Build box, read-only, as of 3d ago', 'On Omarchy, read-only, as of 2m ago']);
		});

		it('Then the header says which copy stopped', () => {
			expect(screen.getByText(/^Build box's copy stopped/)).toBeTruthy();
		});

		it("When another machine's session is chosen, then the list opens on that session there", async () => {
			const option = screen.getByRole<HTMLOptionElement>('option', {
				name: 'orchestrator on Omarchy'
			});
			await fireEvent.change(screen.getByLabelText(/^Session/), {
				target: { value: option.value }
			});

			expect(goto.mock.calls.at(-1)?.[0]).toBe(`${OMARCHY}/list?session=orchestrator`);
		});

		it("When the sessions open, then another machine's log opens there", async () => {
			await userEvent.click(screen.getByRole('button', { name: /all sessions/i }));

			expect(hrefs('Log')).toContain(`${OMARCHY}/session/orchestrator/log`);
		});
	});

	describe("When Kanban shows one workflow's statuses", () => {
		beforeEach(() => inShared(Kanban, 'kanban', '?workflow=work'));

		it('Then a status two machines share is one column, with both their entries', () => {
			const column = screen.getByRole('region', { name: /^doing/ });
			expect(
				['Package Orc Notes for the AUR', 'Desktop app track (Tauri + SvelteKit, read-only)'].map(
					(title) => within(column).queryByText(title) !== null
				)
			).toEqual([true, true]);
		});

		it('Then a status only another machine has gets a column', () => {
			const column = screen.getByRole('region', { name: /^queued/ });
			expect(within(column).getByText('Cache the Linux release image')).toBeTruthy();
		});
	});

	describe('When the map opens', () => {
		beforeEach(() => inShared(Map, 'map'));

		it("Then each other machine's e4 has a card of its own", () => {
			expect(
				['Package Orc Notes for the AUR', 'Cache the Linux release image'].map(
					(title) => within(main()).queryAllByText(title).length
				)
			).toEqual([1, 1]);
		});

		it("Then another machine's card opens its own map there", () => {
			expect(hrefs('Package Orc Notes for the AUR')).toEqual([`${OMARCHY}/map/entry/e4`]);
		});

		it("Then the map is the last view of every machine's part", () => {
			expect(
				['', '@0193a1b2-0000-7000-8000-00000000000b', '@0193a1b2-0000-7000-8000-00000000000c'].map(
					(machine) => lastView(`orc-notes${machine}`)
				)
			).toEqual(['map', 'map', 'map']);
		});

		it("Then each machine's e4 is named with its machine", () => {
			expect(
				within(main())
					.getAllByRole('group', { name: /^e4( |$)/ })
					.map((card) => card.getAttribute('aria-label'))
					.sort()
			).toEqual(['e4', 'e4 on Build box', 'e4 on Omarchy']);
		});
	});

	describe('When the activity opens', () => {
		beforeEach(() => inShared(Activity, 'activity'));

		it("Then another machine's change opens on its machine", () => {
			expect(hrefs(/^Write the desktop test plan/)).toEqual([`${OMARCHY}/entry/e31/version/1`]);
		});

		it("Then another machine's change names its machine", () => {
			expect(placeOf('Write the desktop test plan').textContent).toContain('On Omarchy, read-only');
		});
	});

	describe("When another machine's entry opens", () => {
		beforeEach(() =>
			show(Entry, '/w/[workspace]/entry/[entry]', `${OMARCHY}/entry/e31`, {
				workspace: 'orc-notes@0193a1b2-0000-7000-8000-00000000000b',
				entry: 'e31'
			})
		);

		it('Then the bar says it is read-only', () => {
			expect(screen.getByRole('note', { name: "Omarchy's workspace, read-only" })).toBeTruthy();
		});

		it('Then what blocks it is named as its own machine names it', () => {
			expect(within(main()).getAllByText('Which Linux desktops do we test on?').length).toBe(1);
		});
	});

	describe('When the list opens with a duplicate merged into an entry', () => {
		beforeEach(() => inShared(List, 'list', '?all=1'));

		it('Then the duplicate is not listed', () => {
			expect(within(main()).queryByText('Build the desktop app')).toBeNull();
		});

		it('Then a duplicate that changed since is listed, and says so', () => {
			expect(placeOf('Desktop app builds for Linux').textContent).toContain('Changed since merged');
		});
	});

	describe('When an entry with duplicates merged into it opens', () => {
		beforeEach(() =>
			show(Entry, '/w/[workspace]/entry/[entry]', '/w/orc-notes/entry/e4', {
				workspace: 'orc-notes',
				entry: 'e4'
			})
		);

		it('Then it leads to each of them on its machine', () => {
			expect([...hrefs(/^e5 /), ...hrefs(/^e32 /)]).toEqual([
				`${BUILD_BOX}/entry/e5`,
				`${OMARCHY}/entry/e32`
			]);
		});

		it('Then it says why they were merged', () => {
			expect(
				within(main()).getByText(/^On Omarchy: The same app, tracked on two machines\./)
			).toBeTruthy();
		});
	});

	describe('When an entry linked to a merged duplicate opens', () => {
		beforeEach(() =>
			show(Entry, '/w/[workspace]/entry/[entry]', `${OMARCHY}/entry/e31`, {
				workspace: 'orc-notes@0193a1b2-0000-7000-8000-00000000000b',
				entry: 'e31'
			})
		);

		it('Then the link leads to the entry that is kept', () => {
			expect(hrefs(/^e4 Desktop app track/)).toEqual(['/w/orc-notes/entry/e4']);
		});
	});

	describe('When Settings opens', () => {
		beforeEach(() => show(Settings, '/about'));

		it("Then the workspace can't be deleted", () => {
			expect(
				screen.getByRole<HTMLButtonElement>('button', { name: 'Delete orc-notes…' }).disabled
			).toBe(true);
		});

		it('Then it says how to unlink it first', () => {
			expect(screen.getByText(/orcnotes workspace unlink --reason/)).toBeTruthy();
		});
	});
});
