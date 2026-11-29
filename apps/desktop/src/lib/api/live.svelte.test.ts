import { flushSync } from 'svelte';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { api } from './commands';
import { live, refreshAll, type LiveQuery } from './live.svelte';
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
			reference: `ornotes://${name}`
		}))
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
		backend = mockBackend({ workspaces: () => cards('or-notes') });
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
		expect(query.value?.workspaces.map((w) => w.name)).toEqual(['or-notes']);
	});

	it('Then it has finished loading', () => {
		expect(query.loading).toBe(false);
	});

	describe('When the backend reports a data change', () => {
		beforeEach(async () => {
			backend.set({ workspaces: () => cards('or-notes', 'skills') });
			await emitDataChanged();
			await settle();
		});

		it('Then it holds the new result', () => {
			expect(query.value?.workspaces.map((w) => w.name)).toEqual(['or-notes', 'skills']);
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
			expect(query.value?.workspaces.map((w) => w.name)).toEqual(['or-notes']);
		});
	});
});

describe('Given a live query that was stopped', () => {
	let backend: Backend;

	beforeEach(async () => {
		backend = mockBackend({ workspaces: () => cards('or-notes') });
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
