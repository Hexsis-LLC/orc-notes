import { flushSync } from 'svelte';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { api } from './commands';
import { freshness, live, readsPending, refreshAll, type LiveQuery } from './live.svelte';
import { clearMocks, emitDataChanged, mockBackend, type Backend } from './testing';

type Cards = Awaited<ReturnType<typeof api.workspaces>>;

function cards(...names: string[]): Cards {
	return {
		workspaces: names.map((name) => ({
			name,
			repo_root: null,
			created_at: '2026-11-29T00:00:00.000Z',
			last_activity_at: null,
			open_sessions: 0,
			waiting_on_human: 0,
			reference: `orcnotes://${name}`,
			location: null,
			machines: [],
			former_names: []
		})),
		deleted: []
	};
}

async function settle(): Promise<void> {
	for (let i = 0; i < 5; i++) await new Promise((resolve) => setTimeout(resolve, 0));
	flushSync();
}

describe('Given a live query over the workspaces', () => {
	let backend: Backend;
	let query: LiveQuery<Cards>;
	let stop: () => void;

	beforeEach(async () => {
		backend = mockBackend({ workspaces: () => cards('orc-notes') });
		stop = $effect.root(() => {
			query = live(() => api.workspaces());
		});
		await settle();
	});

	afterEach(async () => {
		stop();
		// Listeners stop asynchronously; let them finish before the mocks go.
		await settle();
		clearMocks();
	});

	it('Then it holds the first result', () => {
		expect(query.value?.workspaces.map((w) => w.name)).toEqual(['orc-notes']);
	});

	it('Then it has finished loading', () => {
		expect(query.loading).toBe(false);
	});

	describe('When the backend reports a data change', () => {
		beforeEach(async () => {
			backend.set({ workspaces: () => cards('orc-notes', 'skills') });
			await emitDataChanged();
			await settle();
		});

		it('Then it holds the new result', () => {
			expect(query.value?.workspaces.map((w) => w.name)).toEqual(['orc-notes', 'skills']);
		});
	});

	describe('When a manual refresh runs', () => {
		beforeEach(async () => {
			backend.set({ workspaces: () => cards('skills') });
			await refreshAll();
			flushSync();
		});

		it('Then it holds the result read by the refresh', () => {
			expect(query.value?.workspaces.map((w) => w.name)).toEqual(['skills']);
		});
	});

	describe('When a manual refresh runs and then the data changes', () => {
		beforeEach(async () => {
			await refreshAll();
			backend.set({ workspaces: () => cards('reading-list') });
			await emitDataChanged();
			await settle();
		});

		it('Then live updates still apply', () => {
			expect(query.value?.workspaces.map((w) => w.name)).toEqual(['reading-list']);
		});
	});

	describe('When a fetch fails after a success', () => {
		beforeEach(async () => {
			backend.set({
				workspaces: () => {
					throw { code: 'DATABASE_BUSY', message: 'The database is busy.', details: null };
				}
			});
			// A refresh with a failed read rejects, so the refresh can say so.
			await refreshAll().catch(() => {});
			flushSync();
		});

		it('Then it reports the error code', () => {
			expect(query.error?.code).toBe('DATABASE_BUSY');
		});

		it('Then it keeps the last good value', () => {
			expect(query.value?.workspaces.map((w) => w.name)).toEqual(['orc-notes']);
		});
	});
});

describe('Given a live query that was stopped', () => {
	let backend: Backend;

	beforeEach(async () => {
		backend = mockBackend({ workspaces: () => cards('orc-notes') });
		const stop = $effect.root(() => {
			live(() => api.workspaces());
		});
		await settle();
		stop();
		await settle();
		await refreshAll();
	});

	afterEach(() => clearMocks());

	it('Then a manual refresh no longer reads it', () => {
		expect(backend.calls.filter((call) => call.command === 'workspaces')).toHaveLength(1);
	});
});

describe('Given a live query keyed by the workspace it reads', () => {
	let query: LiveQuery<Awaited<ReturnType<typeof api.workspace>>>;
	let stop: () => void;
	const route = $state({ workspace: 'orc-notes' });

	beforeEach(async () => {
		mockBackend({
			workspace: ({ workspace }) =>
				workspace === 'orc-notes'
					? {
							workspace: {
								name: 'orc-notes',
								repo_root: null,
								created_at: '',
								last_activity_at: null
							},
							sessions: [],
							workflows: [],
							reference: 'orcnotes://orc-notes'
						}
					: new Promise(() => {})
		});
		route.workspace = 'orc-notes';
		stop = $effect.root(() => {
			query = live(() => api.workspace(route.workspace), { key: () => route.workspace });
		});
		await settle();
	});

	afterEach(async () => {
		stop();
		await settle();
		clearMocks();
	});

	describe('When the key changes and the new read has not arrived yet', () => {
		beforeEach(async () => {
			route.workspace = 'skills';
			await settle();
		});

		it("Then it no longer holds the old workspace's data, and is loading", () => {
			expect([query.value, query.loading]).toEqual([undefined, true]);
		});
	});
});

describe('Given a live query whose read fails after a success', () => {
	let backend: Backend;
	let stop: () => void;

	beforeEach(async () => {
		backend = mockBackend({ workspaces: () => cards('orc-notes') });
		stop = $effect.root(() => {
			live(() => api.workspaces());
		});
		await settle();
		backend.set({
			workspaces: () => {
				throw { code: 'DATABASE_BUSY', message: 'The database is busy.', details: null };
			}
		});
		await emitDataChanged();
		await settle();
	});

	afterEach(async () => {
		stop();
		await settle();
		clearMocks();
	});

	it('Then the app knows a read on screen failed, and why', () => {
		expect([freshness.failing, freshness.reason]).toEqual([true, 'The database is busy.']);
	});

	describe('When the read succeeds again', () => {
		beforeEach(async () => {
			backend.set({ workspaces: () => cards('orc-notes') });
			await emitDataChanged();
			await settle();
		});

		it('Then nothing on screen is failing', () => {
			expect(freshness.failing).toBe(false);
		});
	});
});

// The database screen, or Settings › Workspaces, already says there's no
// database, so Add a project and Settings, which open without one, aren't
// marked "Not up to date" (issue #214).
describe('Given a live query refused because there is no database yet', () => {
	let query: LiveQuery<Cards>;
	let stop: () => void;

	beforeEach(async () => {
		mockBackend({
			workspaces: () => {
				throw {
					code: 'DATABASE_MISSING',
					message: 'No Orc Notes database is at /data/orcnotes.db yet.',
					details: null
				};
			}
		});
		stop = $effect.root(() => {
			query = live(() => api.workspaces());
		});
		await settle();
	});

	afterEach(async () => {
		stop();
		await settle();
		clearMocks();
	});

	it('Then the query holds the refusal', () => {
		expect(query.error?.code).toBe('DATABASE_MISSING');
	});

	it('Then nothing on screen counts as failing', () => {
		expect(freshness.failing).toBe(false);
	});
});

describe('Given two live queries failing, the waiting count with "busy" and then an entry with "no entry"', () => {
	let stopWaiting: () => void;
	let stopEntry: () => void;

	beforeEach(async () => {
		mockBackend({});
		const fails = (message: string) => () => Promise.reject({ code: 'IO', message, details: null });
		stopWaiting = $effect.root(() => {
			live(fails('The database is busy.'));
		});
		await settle();
		stopEntry = $effect.root(() => {
			live(fails('No entry e9 in ws.'));
		});
		await settle();
	});

	afterEach(async () => {
		stopWaiting();
		await settle();
		clearMocks();
	});

	describe("When the entry's query goes, as on Back", () => {
		beforeEach(async () => {
			stopEntry();
			await settle();
		});

		it("Then the reason given is the one still failing, the waiting count's", () => {
			expect([freshness.failing, freshness.reason]).toEqual([true, 'The database is busy.']);
		});
	});
});

describe('Given a live query that has loaded, whose next read is held back', () => {
	let query: LiveQuery<string>;
	let stop: () => void;
	let release: (value: string) => void;

	beforeEach(async () => {
		mockBackend({});
		let reads = 0;
		stop = $effect.root(() => {
			query = live(() => {
				reads += 1;
				if (reads === 1) return Promise.resolve('first');
				return new Promise<string>((resolve) => (release = resolve));
			});
		});
		await settle();
	});

	afterEach(async () => {
		stop();
		await settle();
		clearMocks();
	});

	describe('When it reads again', () => {
		beforeEach(() => {
			void query.refetch();
		});

		it('Then reads are pending until the read settles', () => {
			expect(readsPending()).toBe(true);
		});
	});

	describe('When it reads again and the read settles', () => {
		beforeEach(async () => {
			const read = query.refetch();
			release('second');
			await read;
		});

		it('Then no reads are pending', () => {
			expect(readsPending()).toBe(false);
		});
	});
});
