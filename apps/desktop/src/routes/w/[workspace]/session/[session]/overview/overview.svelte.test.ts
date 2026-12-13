import { render, screen, within } from '@testing-library/svelte';
import { flushSync } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { OverviewInstruction, SessionOverview } from '$lib/api';
import { type Backend, clearMocks, emitDataChanged, mockBackend } from '$lib/api/testing';
import { setHarnesses } from '$lib/format/harness.svelte';
import { currentView } from '$lib/nav/current.svelte';
import { copyReference } from '$lib/nav/copy';
import { settle } from '$lib/testing/entries';
import { testPage } from '$lib/testing/page.svelte';
import Page from './+page.svelte';

vi.mock('$app/state', async () => ({
	page: (await import('$lib/testing/page.svelte')).testPage
}));

const minutesAgo = (m: number) => new Date(Date.now() - m * 60_000).toISOString();
const MAC = { id: '0193a1b2-0000-7000-8000-0000000000aa', name: 'MacBook Pro' };
const LINUX = { id: '0193a1b2-0000-7000-8000-0000000000bb', name: 'Linux desktop' };

const instruction = (
	id: string,
	layer: OverviewInstruction['layer'],
	text: string,
	extra: Partial<OverviewInstruction> = {}
): OverviewInstruction => ({
	id,
	layer,
	harness: layer === 'harness' ? 't3-code' : null,
	cadence: 'start',
	text,
	owner: layer === 'workspace' ? null : MAC,
	pending: null,
	...extra
});

/** The session lead: started in Claude Code, moved to T3 Code 2 h ago. */
const lead = (): SessionOverview => ({
	session: {
		name: 'lead',
		harness: 't3-code',
		state: 'open',
		created_at: minutesAgo(2 * 24 * 60),
		last_activity_at: minutesAgo(4),
		closed_at: null,
		unfinished_count: 6,
		fog_count: 3,
		machine: MAC
	},
	started_in: 'claude-code',
	moves: [{ from: 'claude-code', to: 't3-code', at: minutesAgo(120) }],
	waiting_count: 2,
	instructions: {
		global: [
			instruction('i10', 'global', 'Track every commitment.', {
				pending: { moment: 'start', due_at: minutesAgo(120) }
			}),
			instruction('i20', 'global', 'Ask before adding a dependency.', { cadence: 'every:20' })
		],
		harness: [instruction('i30', 'harness', 'Link each pull request.')],
		machine: [],
		workspace: [
			instruction('i1', 'workspace', 'Use the glossary.', {
				pending: { moment: 'start', due_at: minutesAgo(120) }
			})
		]
	},
	check: {
		state: 'not_due',
		writes_since: 18,
		every: 25,
		active_secs: 19 * 60,
		after_secs: 60 * 60,
		writes_left: 7,
		active_secs_left: 41 * 60
	}
});

let backend: Backend;

/** Shows session `session`'s Overview tab, as the route would. */
function at(session: string, workspace = 'acme-shop') {
	testPage.params = { workspace, session };
	testPage.url = new URL(`http://app/w/${workspace}/session/${session}/overview`);
}

async function show(overview: SessionOverview) {
	backend = mockBackend({ session_overview: () => overview });
	render(Page);
	await settle();
	flushSync();
}

const section = (name: string) => screen.getByRole('region', { name });
const hrefOf = (name: string) => screen.getByRole('link', { name }).getAttribute('href');

describe('Given the session lead, which moved from Claude Code to T3 Code', () => {
	beforeEach(async () => {
		at('lead');
		await show(lead());
	});

	afterEach(() => clearMocks());

	describe('When its Overview renders', () => {
		it('Then its heading is "lead overview"', () => {
			expect(screen.getByRole('heading', { level: 2 }).textContent).toBe('lead overview');
		});

		it('Then the Harness group names T3 Code with its ID beside it', () => {
			expect(
				within(section('Harness')).getAllByText('T3 Code')[0].nextElementSibling?.textContent
			).toBe('t3-code');
		});

		it('Then its move from Claude Code to T3 Code comes before where it started', () => {
			expect(
				within(section('Harness'))
					.getAllByRole('listitem')
					.map((li) => li.querySelector('.move')?.textContent?.replace(/\s+/g, ' ').trim())
			).toEqual(['From Claude Code to T3 Code', 'Started in Claude Code']);
		});

		it('Then its move gives the exact time in its tooltip', () => {
			const time = within(section('Harness')).getAllByRole('listitem')[0].querySelector('time')!;
			expect(time.getAttribute('title')).toBeTruthy();
		});

		it('Then Basics says it is open and not closed', () => {
			const basics = within(section('Basics'));
			const value = (label: string) =>
				basics.getByText(label).nextElementSibling?.textContent?.replace(/\s+/g, ' ').trim();
			expect([value('State'), value('Closed')]).toEqual(['Open', 'Not closed']);
		});

		it('Then Basics names its machine as this machine', () => {
			expect(
				within(section('Basics'))
					.getByText('Machine')
					.nextElementSibling?.textContent?.replace(/\s+/g, ' ')
					.trim()
			).toBe('MacBook Pro This machine');
		});

		it('Then its heading says it is open and when it was last active', () => {
			expect(
				screen
					.getByRole('heading', { level: 2 })
					.nextElementSibling?.textContent?.replace(/\s+/g, ' ')
			).toMatch(/^Open · active \S/);
		});

		it('Then the instruction groups come global, harness, machine, then workspace', () => {
			expect(
				within(section('Instructions'))
					.getAllByRole('heading', { level: 4 })
					.map((h) => h.firstChild?.textContent?.trim())
			).toEqual(['Global', 'Harness · T3 Code', 'Machine · MacBook Pro', 'Workspace']);
		});

		it('Then the machine group with none says so', () => {
			expect(
				within(section('Machine · MacBook Pro instructions')).getByText(
					'None apply to this session.'
				)
			).toBeTruthy();
		});

		it('Then two instructions carry a Pending mark in text', () => {
			expect(within(section('Instructions')).getAllByText('Pending').length).toBe(2);
		});

		it('Then a global instruction links to it on the Instructions screen', () => {
			expect(
				within(section('Instructions'))
					.getByText('Track every commitment.')
					.closest('a')
					?.getAttribute('href')
			).toBe(`/instructions?focus=${MAC.id}:i10`);
		});

		it("Then a workspace instruction links to it on the workspace's Instructions", () => {
			expect(
				within(section('Instructions'))
					.getByText('Use the glossary.')
					.closest('a')
					?.getAttribute('href')
			).toBe('/w/acme-shop/instructions?focus=i1');
		});

		it('Then the context check says how much is left before it comes due', () => {
			expect(
				within(section('Context check'))
					.getByText(/^Not due\./)
					.closest('p')
					?.textContent?.replace(/\s+/g, ' ')
					.trim()
			).toBe('Not due. 7 writes or 41 min of writing left.');
		});

		it('Then the unfinished count links to the list of its unfinished entries', () => {
			expect(hrefOf('Unfinished: 6 entries')).toBe('/w/acme-shop/list?session=lead');
		});

		it('Then the waiting count links to the list of what waits on you', () => {
			expect(hrefOf('Waiting on you: 2 entries')).toBe(
				'/w/acme-shop/list?session=lead&needs-human=true'
			);
		});

		it("Then the open fog count links to the session's map", () => {
			expect(hrefOf('Open fog: 3 items')).toBe('/w/acme-shop/map/session/lead');
		});

		it("Then each count link's name starts with the label it shows", () => {
			expect(
				within(section('Its work'))
					.getAllByRole('link')
					.filter((link) => link.classList.contains('metric'))
					.map((link) => link.getAttribute('aria-label'))
			).toEqual(['Unfinished: 6 entries', 'Waiting on you: 2 entries', 'Open fog: 3 items']);
		});

		// WebKit drops the list role of a list styled without bullets.
		it('Then each list keeps its list role without bullets', () => {
			const lists = [...document.querySelectorAll('ol, ul')];
			expect(lists.filter((list) => list.getAttribute('role') !== 'list')).toEqual([]);
		});

		it('Then it links to its Log tab', () => {
			expect(
				within(section('Its work')).getByRole('link', { name: 'Log' }).getAttribute('href')
			).toBe('/w/acme-shop/session/lead/log');
		});

		it('Then the tab holds no control that acts on anything', () => {
			expect(screen.queryAllByRole('button').length + screen.queryAllByRole('textbox').length).toBe(
				0
			);
		});
	});

	describe('When Copy link is chosen', () => {
		beforeEach(async () => {
			backend.set({
				session_overview: () => lead(),
				build_reference: ({ target }) => ({
					reference: `orcnotes://${JSON.stringify(target)}`
				})
			});
			// What the app's Copy link does with the screen's target.
			await copyReference(currentView.target!);
		});

		it("Then the clipboard holds the session's reference", () => {
			expect(backend.clipboard).toEqual([
				'orcnotes://{"kind":"session","workspace":"acme-shop","session":"lead"}'
			]);
		});
	});

	describe('When another connection acknowledges its pending instructions', () => {
		beforeEach(async () => {
			const acknowledged = lead();
			acknowledged.instructions.global[0].pending = null;
			acknowledged.instructions.workspace[0].pending = null;
			backend.set({ session_overview: () => acknowledged });
			await emitDataChanged();
			await settle();
			flushSync();
		});

		it('Then no Pending mark is left, without a refresh', () => {
			expect(within(section('Instructions')).queryAllByText('Pending')).toEqual([]);
		});
	});
});

describe('Given a session that never moved, with no work', () => {
	beforeEach(async () => {
		at('lead');
		const overview = lead();
		overview.moves = [];
		overview.started_in = 't3-code';
		overview.session.unfinished_count = 0;
		await show(overview);
	});

	afterEach(() => clearMocks());

	it('When its Overview renders, then it says it always ran in T3 Code', () => {
		expect(within(section('Harness')).getByText('Always ran in T3 Code')).toBeTruthy();
	});

	it('When its Overview renders, then its zero count is dimmed and still links', () => {
		const zero = screen.getByRole('link', { name: 'Unfinished: 0 entries' });
		expect([zero.classList.contains('zero'), zero.getAttribute('href')]).toEqual([
			true,
			'/w/acme-shop/list?session=lead'
		]);
	});
});

describe('Given a session whose context check is due', () => {
	beforeEach(async () => {
		at('lead');
		const overview = lead();
		overview.check = {
			state: 'due',
			writes_since: 25,
			every: 25,
			active_secs: 2520,
			after_secs: 3600
		};
		await show(overview);
	});

	afterEach(() => clearMocks());

	it('When its Overview renders, then the check says it is due', () => {
		expect(within(section('Context check')).getByText(/^Due\./)).toBeTruthy();
	});
});

describe('Given a closed session', () => {
	beforeEach(async () => {
		at('lead');
		const overview = lead();
		overview.session.state = 'closed';
		overview.session.closed_at = minutesAgo(30);
		overview.check = { state: 'closed' };
		await show(overview);
	});

	afterEach(() => clearMocks());

	it("When its Overview renders, then the check says it doesn't run", () => {
		expect(
			within(section('Context check')).getByText("A closed session's context check doesn't run.")
		).toBeTruthy();
	});
});

describe("Given another machine's session whose copy can't tell its check", () => {
	beforeEach(async () => {
		at('lead', `acme-shop@${LINUX.id}`);
		const overview = lead();
		overview.session.machine = LINUX;
		overview.check = { state: 'unknown' };
		overview.held_on = { machine: LINUX, as_of: null, stopped: null };
		await show(overview);
	});

	afterEach(() => clearMocks());

	it('When its Overview renders, then the check says only that machine knows', () => {
		expect(within(section('Context check')).getByText('Known only on Linux desktop.')).toBeTruthy();
	});

	it('When its Overview renders, then Basics labels its machine read-only', () => {
		expect(
			within(section('Basics'))
				.getByText('Machine')
				.nextElementSibling?.textContent?.replace(/\s+/g, ' ')
				.trim()
		).toBe('Linux desktop Read-only');
	});
});

describe('Given a session in the registered harness Pi, moved there from Codex', () => {
	beforeEach(async () => {
		setHarnesses([{ id: 'pi', name: 'Pi', built_in: false, machine: null }]);
		at('lead');
		const overview = lead();
		overview.session.harness = 'pi';
		overview.started_in = 'codex';
		overview.moves = [{ from: 'codex', to: 'pi', at: minutesAgo(30) }];
		await show(overview);
	});

	afterEach(() => {
		clearMocks();
		setHarnesses([]);
	});

	describe('When its Overview renders', () => {
		it('Then the Harness group names Pi with its ID beside it', () => {
			expect(within(section('Harness')).getAllByText('Pi')[0].nextElementSibling?.textContent).toBe(
				'pi'
			);
		});

		it('Then its move names Pi by its display name', () => {
			expect(
				within(section('Harness'))
					.getAllByRole('listitem')[0]
					.querySelector('.move')
					?.textContent?.replace(/\s+/g, ' ')
					.trim()
			).toBe('From Codex to Pi');
		});

		it("Then its harness instructions' group names Pi", () => {
			expect(screen.getByRole('region', { name: 'Harness · Pi instructions' })).toBeTruthy();
		});
	});
});
