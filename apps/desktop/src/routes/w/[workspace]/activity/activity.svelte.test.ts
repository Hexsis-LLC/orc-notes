import { fireEvent, render, screen } from '@testing-library/svelte';
import { flushSync } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { ActivityItem } from '$lib/api';
import { type Backend, clearMocks, mockBackend } from '$lib/api/testing';
import { workspaceContext } from '$lib/components/workspace/context';
import { settle, testSessions, testWorkflows } from '$lib/testing/entries';
import Page from './+page.svelte';

const state = vi.hoisted(() => ({ url: new URL('http://app/w/ws/activity') }));
vi.mock('$app/state', () => ({
	page: {
		get params() {
			return { workspace: 'ws' };
		},
		get url() {
			return state.url;
		}
	}
}));
vi.mock('$app/navigation', () => ({ goto: vi.fn() }));

// 150 versions of entries e1 to e3, newest (id 150) first; e1's first is id 1.
const items: ActivityItem[] = Array.from({ length: 150 }, (_, i) => {
	const id = 150 - i;
	return {
		version_id: id,
		entry: `e${(id % 3) + 1}`,
		title: `Entry ${(id % 3) + 1}`,
		version: Math.ceil(id / 3),
		session: id % 2 ? 's1' : 's2',
		written_at: new Date(Date.UTC(2026, 10, 28, 0, id)).toISOString(),
		changed: ['body']
	};
});

// The backend's paging: 100 at a time, older than `before`.
function activity(args: Record<string, unknown>) {
	const older = items.filter(
		(item) =>
			(args.before == null || item.version_id < Number(args.before)) &&
			(args.session == null || item.session === args.session)
	);
	const page = older.slice(0, 100);
	return {
		items: page,
		next_before: older.length > 100 ? page[page.length - 1].version_id : null
	};
}

let backend: Backend;

async function show(search = '') {
	state.url = new URL(`http://app/w/ws/activity${search}`);
	backend = mockBackend({ activity });
	render(Page, {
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

const rowLinks = () => screen.getAllByRole('link');

describe('Given a workspace with 150 versions', () => {
	afterEach(() => clearMocks());

	describe('When its activity opens', () => {
		beforeEach(() => show());

		it('Then the newest 100 versions appear, newest first', () => {
			expect(rowLinks().map((a) => a.closest('li')!.querySelector('.id')!.textContent)).toEqual(
				items.slice(0, 100).map((item) => item.entry)
			);
		});

		it('Then a version opens its comparison with the version before it', () => {
			const newest = rowLinks()[0];

			expect(newest.getAttribute('href')).toBe('/w/ws/entry/e1/compare/49..50');
		});
	});

	describe('When more is loaded', () => {
		beforeEach(async () => {
			await show();
			await fireEvent.click(screen.getByRole('button', { name: 'Load more' }));
			await settle();
			flushSync();
		});

		it('Then the older 50 versions follow the first 100', () => {
			expect(rowLinks()).toHaveLength(150);
		});

		it('Then the older page is read from before the last version shown', () => {
			expect(backend.calls.at(-1)).toEqual({
				command: 'activity',
				args: { workspace: 'ws', before: 51 }
			});
		});

		it("Then an entry's first version opens that version", () => {
			const first = rowLinks().find((a) => a.textContent === 'Entry 2v1')!;

			expect(first.getAttribute('href')).toBe('/w/ws/entry/e2/version/1');
		});
	});

	describe('When the activity opens filtered to session s1', () => {
		beforeEach(() => show('?session=s1'));

		it('Then only s1 is read', () => {
			expect(backend.calls[0].args).toEqual({ workspace: 'ws', session: 's1' });
		});
	});
});
