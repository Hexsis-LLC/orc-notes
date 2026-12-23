import { fireEvent, render, screen } from '@testing-library/svelte';
import { flushSync } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { Filter, MapResult } from '$lib/api';
import { clearMocks, mockBackend } from '$lib/api/testing';
import { workspaceContext } from '$lib/components/workspace/context';
import { currentView } from '$lib/nav/current.svelte';
import { dismissedFog as fogPreference } from '$lib/prefs/preferences.svelte';
import { settle, summary, testSessions, testWorkflows } from '$lib/testing/entries';
import { chainSession, fog, node, sessionMap } from '$lib/testing/map';
import { layoutMap } from './layout';
import MapScreen from './MapScreen.svelte';

vi.mock('$app/navigation', () => ({ goto: vi.fn() }));

const context = () =>
	workspaceContext({
		value: {
			workspace: { name: 'ws', repo_root: null, created_at: '', last_activity_at: null },
			sessions: testSessions,
			workflows: testWorkflows,
			reference: 'orcnotes://ws'
		}
	});

// Every entry in AC-009's session, e5 and e6 inside e4, all in session s1.
const everything = [
	summary('e1', { status_group: 'in_progress', session: 's1' }),
	summary('e2', { status_group: 'todo', session: 's1' }),
	summary('e3', { status_group: 'todo', session: 's1', title: 'Deploy it' }),
	summary('e4', { status_group: 'todo', session: 's1' }),
	summary('e5', { status_group: 'todo', session: 's1', parent: 'e4' }),
	summary('e6', { status_group: 'todo', session: 's1', parent: 'e4' })
];

async function show(
	map: MapResult,
	scope: { session?: string; entry?: string },
	filter: Filter = {},
	workspace = 'ws'
) {
	mockBackend({
		map: () => map,
		entries: (args) => {
			const asked = args.filter as Filter;
			return {
				entries: asked.text
					? everything.filter((e) => e.title.toLowerCase().includes(asked.text!.toLowerCase()))
					: everything,
				fog: []
			};
		}
	});
	render(MapScreen, {
		props: { workspace, scope, filter, path: '/w/ws/map' },
		context: context()
	});
	await settle();
	flushSync();
}

const card = (id: string) => document.querySelector<HTMLElement>(`[data-entry="${id}"]`)!;

describe("Given AC-009's session map", () => {
	afterEach(() => clearMocks());

	describe("When e4's card is activated and e4's own map shows", () => {
		beforeEach(() =>
			show(
				{ scope: 'entry', entry: chainSession.sessions[0].entries[3], sessions: [] },
				{ entry: 'e4' }
			)
		);

		it("Then its children are the map's cards", () => {
			expect([card('e5') !== null, card('e6') !== null]).toEqual([true, true]);
		});

		it('Then the breadcrumb is its lineage, up to the workspace map centred on e4', () => {
			expect(currentView.crumbs.map((c) => [c.id ?? c.label, c.href, c.place?.key])).toEqual([
				['ws', '/w/ws', undefined],
				['Map', '/w/ws/map?focus=e4', 'ws/e4'],
				['e4', undefined, undefined]
			]);
		});
	});

	describe("When e5's own map shows, e5 inside e4", () => {
		beforeEach(() => show({ scope: 'entry', entry: node('e5'), sessions: [] }, { entry: 'e5' }));

		it("Then the breadcrumb's e4 opens e4's map with e5 highlighted", () => {
			expect(currentView.crumbs.map((c) => [c.id ?? c.label, c.href, c.place?.key])).toEqual([
				['ws', '/w/ws', undefined],
				['Map', '/w/ws/map?focus=e4', 'ws/e4'],
				['e4', '/w/ws/map/entry/e4?focus=e5', 'ws/e5'],
				['e5', undefined, undefined]
			]);
		});

		it("Then the map's header names e5 as the map's entry, with the map glyph", () => {
			const header = document.querySelector('.root')!;

			expect([
				header.querySelector('.glyph .icon') !== null,
				header.querySelector('.id')?.textContent
			]).toEqual([true, 'e5']);
		});
	});

	describe('When a text filter matches one of its cards', () => {
		beforeEach(() => show(chainSession, { session: 's1' }, { text: 'deploy' }));

		it('Then the other cards are dimmed', () => {
			expect(
				['e1', 'e2', 'e3', 'e4'].filter((id) => card(id).classList.contains('dimmed'))
			).toEqual(['e1', 'e2', 'e4']);
		});

		it('Then every card keeps its column', () => {
			const unfiltered = layoutMap(chainSession).cards;

			expect(['e1', 'e2', 'e3', 'e4'].map((id) => card(id).style.left)).toEqual(
				['e1', 'e2', 'e3', 'e4'].map((id) => `${unfiltered[id].x + 24}px`)
			);
		});
	});
});

describe('Given a session with open fog f1 and dismissed fog f2 with the reason "answered"', () => {
	const map = sessionMap(
		[node('e1')],
		[fog('f1'), fog('f2', { resolution: 'dismissed', reason: 'answered' })]
	);
	const fogText = () => [...document.querySelectorAll('.fog-card')].map((f) => f.textContent);

	beforeEach(() => {
		localStorage.clear();
		fogPreference.set(false);
	});

	afterEach(() => clearMocks());

	describe('When its map renders', () => {
		beforeEach(() => show(map, { session: 's1' }));

		it('Then f1 shows and f2 does not', () => {
			expect(fogText().map((t) => t!.includes('Fog f1') || t!.includes('Fog f2'))).toEqual([true]);
		});
	});

	describe('When "Show dismissed fog" is turned on', () => {
		beforeEach(async () => {
			await show(map, { session: 's1' });
			await fireEvent.click(screen.getByRole('button', { name: /Show dismissed fog/ }));
			flushSync();
		});

		it('Then f2 shows, marked dismissed with "answered"', () => {
			expect(fogText().find((t) => t!.includes('Fog f2'))).toMatch(
				/Dismissed fog.*Dismissed: answered/
			);
		});

		it('Then the toggle stays on when the map opens again', () => {
			expect(localStorage.getItem('orcnotes.showDismissedFog')).toBe('true');
		});
	});
});

describe("Given AC-009's session map filtered by text, whose filter read fails", () => {
	beforeEach(async () => {
		mockBackend({
			map: () => chainSession,
			entries: (args) => {
				if ((args.filter as Filter).text) {
					throw { code: 'IO', message: 'the database is busy', details: null };
				}
				return { entries: everything, fog: [] };
			}
		});
		render(MapScreen, {
			props: {
				workspace: 'ws',
				scope: { session: 's1' },
				filter: { text: 'deploy' },
				path: '/w/ws/map'
			},
			context: context()
		});
		await settle();
		flushSync();
	});

	afterEach(() => clearMocks());

	it("When the map shows, then it says the filters couldn't be applied, and why", () => {
		expect(document.querySelector('.filter-error')?.textContent?.trim()).toBe(
			"Couldn't apply the filters: the database is busy. Every card shows undimmed."
		);
	});
});

describe("Given session s1's map", () => {
	afterEach(() => clearMocks());

	describe('When it shows', () => {
		beforeEach(() => show(chainSession, { session: 's1' }));

		it("Then its header opens s1's Overview", () => {
			expect(document.querySelector('.root')?.querySelector('a')?.getAttribute('href')).toBe(
				'/w/ws/session/s1/overview'
			);
		});
	});
});

describe("Given another machine's workspace", () => {
	afterEach(() => clearMocks());

	it('When its map shows, then its label names the workspace without its machine', async () => {
		await show(chainSession, {}, {}, 'ws@id-omarchy');

		expect(screen.getAllByRole('region', { name: 'Workspace map: ws' })).not.toEqual([]);
	});
});
