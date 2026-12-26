import { render, screen, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { flushSync } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { FogItem } from '$lib/api';
import { clearMocks, emitDataChanged, mockBackend, type Backend } from '$lib/api/testing';
import { currentView } from '$lib/nav/current.svelte';
import { dismissedFog } from '$lib/prefs/preferences.svelte';
import { localDate, localDateTime } from '$lib/format/time';
import {
	resolveWhereWritten,
	settle,
	summary,
	testSessions,
	testWorkflows
} from '$lib/testing/entries';
import { workspaceContext } from '../workspace/context';
import EntryDetail from './EntryDetail.svelte';

const goto = vi.hoisted(() => vi.fn());
vi.mock('$app/navigation', () => ({ goto }));

const fog = (
	id: string,
	resolution: FogItem['resolution'],
	reason: string | null = null
): FogItem => ({
	id,
	title: `Fog ${id}`,
	session: 'orchestrator',
	entry: 'e1',
	created_at: '2026-11-28T00:00:00.000Z',
	updated_at: '2026-11-28T00:00:00.000Z',
	resolution,
	resolved_at: resolution ? '2026-11-28T01:00:00.000Z' : null,
	reason,
	promoted_entry: null
});

function backend(note: string | null, fogItems: FogItem[] = []): Backend {
	return mockBackend(backendHandlers(note, fogItems));
}

/** The backend's answers for e1, which sits inside `parent` when one is given. */
function backendHandlers(
	note: string | null,
	fogItems: FogItem[] = [],
	parent: string | null = null
) {
	return {
		entry: () => ({
			entry: {
				...summary('e1', {
					status_group: 'waiting',
					needs_human: note !== null,
					has_human_note: note !== null,
					title: 'Pick a design',
					parent
				}),
				body: 'The agent body.',
				blocked_by: [],
				related_to: [],
				created_at: '2026-11-28T00:00:00.000Z'
			},
			children: [],
			blocks: [],
			fog: fogItems,
			deleted_links: []
		}),
		human_note: () => ({ entry: 'e1', version: 2, human_note: note }),
		history: () => ({
			entry: 'e1',
			versions: [
				{
					version: 1,
					written_at: '2026-11-28T00:00:00.000Z',
					session: 'orchestrator',
					changed: ['created'],
					reason: null
				}
			]
		}),
		entries: () => ({ entries: [], fog: [] }),
		build_reference: () => ({ reference: 'orcnotes://ws/entry/e1/human-note' })
	};
}

async function show(focusNote = false, workspace = 'ws') {
	render(EntryDetail, {
		props: { workspace, entry: 'e1', focusNote },
		context: workspaceContext({
			value: {
				workspace: { name: 'ws', repo_root: null, created_at: '', last_activity_at: null },
				sessions: testSessions,
				workflows: testWorkflows,
				reference: 'orcnotes://ws'
			}
		})
	});
	await settle();
	flushSync();
}

const agentNotes = () => screen.getByText('Agent notes').closest('details') as HTMLDetailsElement;

describe('Given an entry with a human note and a body', () => {
	beforeEach(async () => {
		backend('Pick **one** design.\n\nThe rest of the note.');
		await show();
	});

	afterEach(() => clearMocks());

	describe('When its detail renders', () => {
		it('Then the human note renders first as Markdown', () => {
			const note = screen.getByRole('region', { name: /^Note for you on / });

			expect(note.querySelector('strong')?.textContent).toBe('one');
		});

		it("Then its Session field links to the session's Overview", () => {
			const field = screen.getByText('Session', { selector: 'dt' }).nextElementSibling!;

			expect(field.querySelector('a')?.getAttribute('href')).toBe(
				'/w/ws/session/orchestrator/overview'
			);
		});

		it('Then the body is inside a collapsed Agent notes section', () => {
			expect(agentNotes().open).toBe(false);
		});
	});

	describe('When Agent notes is expanded', () => {
		beforeEach(() => userEvent.click(screen.getByText('Agent notes')));

		it('Then the body shows', () => {
			expect(agentNotes().open && agentNotes().textContent).toContain('The agent body.');
		});
	});
});

// A link without a machine means the machine whose text it's in (issue #325).
describe.each([
	{ whose: "Omarchy's", workspace: 'ws@id-omarchy', opens: '/m/id-omarchy/w/ws/entry/e2' },
	{ whose: "this machine's", workspace: 'ws', opens: '/w/ws/entry/e2' }
])('Given $whose entry whose notes link to e2 without a machine', ({ workspace, opens }) => {
	beforeEach(async () => {
		goto.mockReset();
		const handlers = backendHandlers('See [the ask](orcnotes://ws/entry/e2).');
		mockBackend({
			...handlers,
			entry: () => {
				const shown = handlers.entry();
				return {
					...shown,
					entry: { ...shown.entry, body: 'See [the work](orcnotes://ws/entry/e2).' }
				};
			},
			resolve_reference: resolveWhereWritten
		});
		await show(false, workspace);
	});

	afterEach(() => clearMocks());

	it.each([
		['the human note', 'the ask'],
		["the agent's notes", 'the work']
	])('When the link in %s is followed, then it opens on that machine', async (_, name) => {
		await userEvent.click(screen.getByText(name));
		await settle();

		expect(goto.mock.calls.map(([route]) => route)).toEqual([opens]);
	});
});

describe('Given an entry with no human note', () => {
	beforeEach(async () => {
		backend(null);
		await show();
	});

	afterEach(() => clearMocks());

	it('Then it says the entry has no human note', () => {
		expect(screen.getByText('No human note yet.')).toBeTruthy();
	});

	it('Then Agent notes is expanded', () => {
		expect(agentNotes().open).toBe(true);
	});
});

describe("Given e2's human-note link when e2 has no note", () => {
	let calls: Backend;

	beforeEach(async () => {
		calls = backend(null);
		await show(true);
	});

	afterEach(() => clearMocks());

	it('Then the detail says a person asked for a human note and names the command', () => {
		expect(screen.getByText(/A person asked for a human note/).textContent).toContain(
			'orcnotes entry human-note set'
		);
	});

	it('When the ask link is copied, then the core builds the human-note reference', async () => {
		await userEvent.click(screen.getByRole('button', { name: /ask for a note/ }));
		await settle();

		expect(calls.calls).toContainEqual({
			command: 'build_reference',
			args: { target: { kind: 'human_note', workspace: 'ws', entry: 'e1' } }
		});
	});
});

describe("Given e1's human-note link when e1 has a note", () => {
	beforeEach(async () => {
		backend('Decide now.');
		await show(true);
	});

	afterEach(() => clearMocks());

	it('Then the human note takes focus', () => {
		expect(document.activeElement).toBe(screen.getByRole('region', { name: /^Note for you on / }));
	});
});

describe('Given an entry holding open fog f3 and dismissed fog f4', () => {
	beforeEach(async () => {
		dismissedFog.set(false);
		backend(null, [fog('f3', null), fog('f4', 'dismissed', 'answered')]);
		await show();
	});

	afterEach(() => {
		dismissedFog.set(false);
		clearMocks();
	});

	it('When its detail renders with the toggle off, then f3 is listed', () => {
		expect(screen.getByText('Fog f3')).toBeTruthy();
	});

	it('When its detail renders with the toggle off, then f4 is not listed', () => {
		expect(screen.queryByText('Fog f4')).toBeNull();
	});

	describe('When Show dismissed fog is turned on', () => {
		beforeEach(() => userEvent.click(screen.getByRole('button', { name: /Show dismissed fog/ })));

		it('Then f4 shows, marked dismissed with its reason', () => {
			expect(screen.getByText('Dismissed: answered')).toBeTruthy();
		});
	});
});

describe('Given a top-level entry e1 opened from anywhere', () => {
	beforeEach(async () => {
		backend('Pick **one** design.');
		await show();
	});

	afterEach(() => clearMocks());

	describe('When its detail renders', () => {
		it("Then Show on map opens the workspace map centred on e1's card", () => {
			const link = screen.getByRole('link', { name: 'Show on map' });

			expect([link.getAttribute('href'), link.dataset.showPlace]).toEqual([
				'/w/ws/map?focus=e1',
				'ws/e1'
			]);
		});
	});
});

describe('Given e1 inside e4 inside e2, reached straight from a link', () => {
	beforeEach(async () => {
		localStorage.setItem('orcnotes.view.ws', 'map');
		mockBackend({
			...backendHandlers('A note.', [], 'e4'),
			entries: () => ({
				entries: [
					summary('e2', { status_group: 'in_progress', title: 'Outer' }),
					summary('e4', { status_group: 'in_progress', title: 'Desktop app track', parent: 'e2' }),
					summary('e1', { status_group: 'waiting', title: 'Pick a design', parent: 'e4' })
				],
				fog: []
			})
		});
		await show();
	});

	afterEach(() => {
		localStorage.clear();
		clearMocks();
	});

	it('Then the breadcrumb shows its whole lineage on the map', () => {
		expect(currentView.crumbs.map((c) => [c.id ?? c.label, c.label])).toEqual([
			['ws', 'ws'],
			['Map', 'Map'],
			['e2', 'Outer'],
			['e4', 'Desktop app track'],
			['e1', 'Pick a design']
		]);
	});
});

describe("Given e1's detail on screen", () => {
	let rerender: (props: { workspace: string; entry: string }) => Promise<void>;
	let backendNow: Backend;

	beforeEach(async () => {
		backendNow = backend('Pick **one** design.');
		const rendered = render(EntryDetail, {
			props: { workspace: 'ws', entry: 'e1' },
			context: workspaceContext({
				value: {
					workspace: { name: 'ws', repo_root: null, created_at: '', last_activity_at: null },
					sessions: testSessions,
					workflows: testWorkflows,
					reference: 'orcnotes://ws'
				}
			})
		});
		rerender = rendered.rerender;
		await settle();
		flushSync();
	});

	afterEach(() => clearMocks());

	describe('When the page moves to e4, whose read fails', () => {
		beforeEach(async () => {
			backendNow.set({
				...backendHandlers(null),
				entry: () => {
					throw { code: 'ENTRY_NOT_FOUND', message: 'No entry e4 in ws.', details: null };
				}
			});
			await rerender({ workspace: 'ws', entry: 'e4' });
			await settle();
			flushSync();
		});

		it("Then it shows e4's error, not e1's title", () => {
			expect([
				screen.queryByText('Pick a design'),
				screen.getByText(/No entry e4 in ws\./) !== null
			]).toEqual([null, true]);
		});
	});
});

describe('Given an entry removed for good', () => {
	const deleted_at = '2026-01-03T20:00:00.000Z';
	const removed = {
		...backendHandlers(null),
		entry: () => {
			throw {
				code: 'ENTRY_REMOVED',
				message: 'e1 was deleted on 3 January 2026 and has been removed for good',
				details: { entry: 'e1', deleted_at }
			};
		}
	};
	const text = `e1 was deleted on ${localDate(deleted_at)} and has been removed for good.`;

	afterEach(() => clearMocks());

	it('When its page is opened, then it says when it was deleted and that it is gone', async () => {
		mockBackend(removed);

		render(EntryDetail, { props: { workspace: 'ws', entry: 'e1' } });
		await settle();
		flushSync();

		expect(screen.queryByText(text)).not.toBeNull();
	});

	it('When it goes while its page is open, then the page says only that', async () => {
		const answers = backend(null);
		await show();
		answers.set(removed);

		await emitDataChanged();
		await settle();
		flushSync();

		expect(document.body.textContent?.trim()).toBe(text);
	});
});

/** The answers for e1 with `extra` on its entry. */
function withEntry(extra: Record<string, unknown>) {
	const handlers = backendHandlers(null);
	const read = handlers.entry();
	mockBackend({ ...handlers, entry: () => ({ ...read, entry: { ...read.entry, ...extra } }) });
}

/** The side panel's row named `label`, or null. */
const row = (label: string) => screen.queryByText(label, { selector: 'dt' })?.parentElement ?? null;

describe('Given e1 parked until a time or until e2 finishes, with a reason and a near deadline', () => {
	const hour = 60 * 60_000;
	const revisit = new Date(Date.now() + 26 * hour).toISOString();
	const deadline = new Date(Date.now() + 5.5 * hour).toISOString();

	beforeEach(async () => {
		withEntry({
			parked: true,
			revisit_at: revisit,
			wake_on: { entry: 'e2', title: 'Build it', finished: false },
			park_reason: 'Until the build lands',
			deadline_at: deadline,
			deadline_state: 'near'
		});
		await show();
	});
	afterEach(() => clearMocks());

	it('Then Parked gives the local time it is parked until', () => {
		expect(row('Parked')!.querySelector('time')!.textContent).toBe(localDateTime(revisit));
	});

	it('Then Parked links the entry it waits on', () => {
		const link = within(row('Parked')!).getByRole('link');
		expect([link.textContent!.replace(/\s+/g, ' ').trim(), link.getAttribute('href')]).toEqual([
			'e2 Build it',
			'/w/ws/entry/e2'
		]);
	});

	it('Then Park reason gives the reason', () => {
		expect(row('Park reason')!.querySelector('dd')!.textContent).toBe('Until the build lands');
	});

	it('Then Deadline gives its local time and that it is due, marked near', () => {
		const shown = row('Deadline')!.querySelector<HTMLElement>('.deadline')!;
		expect([
			row('Deadline')!.querySelector('time')!.textContent,
			shown.firstChild!.textContent,
			shown.dataset.state
		]).toEqual([localDateTime(deadline), 'Due in 5 hours', 'near']);
	});

	it('Then neither the park nor the deadline offers an action', () => {
		const rows = [row('Parked')!, row('Park reason')!, row('Deadline')!];
		expect(rows.flatMap((r) => within(r).queryAllByRole('button'))).toEqual([]);
	});
});

describe('Given finished e1, which missed its deadline and was once parked', () => {
	beforeEach(async () => {
		withEntry({
			status_group: 'done',
			status: 'done',
			parked: false,
			revisit_at: '2026-11-27T00:00:00.000Z',
			park_reason: 'Waited on a review',
			deadline_at: '2026-11-28T00:00:00.000Z',
			deadline_state: 'missed'
		});
		await show();
	});
	afterEach(() => clearMocks());

	it('Then Deadline reads missed', () => {
		const shown = row('Deadline')!.querySelector<HTMLElement>('.deadline')!;
		expect([shown.firstChild!.textContent, shown.dataset.state]).toEqual(['Missed', 'missed']);
	});

	it('Then it shows no park', () => {
		expect([row('Parked'), row('Park reason')]).toEqual([null, null]);
	});
});

describe('Given e1 parked until e2 finishes, with no reason', () => {
	beforeEach(async () => {
		withEntry({
			parked: true,
			wake_on: { entry: 'e2', title: 'Build it', finished: false }
		});
		await show();
	});
	afterEach(() => clearMocks());

	it('Then Parked reads "Until this finishes:" over e2', () => {
		const lines = [...row('Parked')!.querySelector('dd')!.children].map((c) =>
			c.textContent!.replace(/\s+/g, ' ').trim()
		);
		expect(lines).toEqual(['Until this finishes:', 'e2 Build it']);
	});

	it('Then it has no Park reason row', () => {
		expect(row('Park reason')).toBeNull();
	});
});

/** Shows e1 with fake timers running, settling its reads. */
async function showWithFakeTimers() {
	render(EntryDetail, {
		props: { workspace: 'ws', entry: 'e1', focusNote: false },
		context: workspaceContext({
			value: {
				workspace: { name: 'ws', repo_root: null, created_at: '', last_activity_at: null },
				sessions: testSessions,
				workflows: testWorkflows,
				reference: 'orcnotes://ws'
			}
		})
	});
	const settled = settle();
	await vi.advanceTimersByTimeAsync(10);
	await settled;
	flushSync();
}

// With the view open and no data change, the park ends at its revisit time
// and a later deadline turns near at the time the read gives (review cycle
// 1, BUG-002).
describe('Given e1 parked until a revisit time an hour away, with no trigger, on screen', () => {
	const hour = 60 * 60_000;

	beforeEach(async () => {
		vi.useFakeTimers();
		withEntry({
			parked: true,
			revisit_at: new Date(Date.now() + hour).toISOString(),
			park_reason: 'Until the freeze lifts'
		});
		await showWithFakeTimers();
	});
	afterEach(() => {
		clearMocks();
		vi.useRealTimers();
	});

	describe("When the app's clock runs two hours on with no data change", () => {
		beforeEach(async () => {
			await vi.advanceTimersByTimeAsync(2 * hour);
			flushSync();
		});

		it('Then it shows no park', () => {
			expect([row('Parked'), row('Park reason')]).toEqual([null, null]);
		});
	});
});

describe('Given e1 with a deadline three days away that turns near in a day, on screen', () => {
	const day = 24 * 60 * 60_000;

	beforeEach(async () => {
		vi.useFakeTimers();
		withEntry({
			deadline_at: new Date(Date.now() + 3 * day).toISOString(),
			deadline_state: 'later',
			deadline_near_at: new Date(Date.now() + day).toISOString()
		});
		await showWithFakeTimers();
	});
	afterEach(() => {
		clearMocks();
		vi.useRealTimers();
	});

	describe("When the app's clock runs a day and a half on with no data change", () => {
		beforeEach(async () => {
			await vi.advanceTimersByTimeAsync(1.5 * day);
			flushSync();
		});

		it('Then its deadline is marked near', () => {
			expect(row('Deadline')!.querySelector<HTMLElement>('.deadline')!.dataset.state).toBe('near');
		});
	});
});
