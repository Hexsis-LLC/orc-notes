import { render, screen, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { flushSync } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { clearMocks, mockBackend, type Backend } from '$lib/api/testing';
import VersionList from '$lib/components/entry/VersionList.svelte';
import { workspaceContext } from '$lib/components/workspace/context';
import { resolveWhereWritten, settle, testSessions, testWorkflows } from '$lib/testing/entries';
import ComparePage from './compare/[range]/+page.svelte';
import { currentView } from '$lib/nav/current.svelte';
import VersionPage from './version/[n]/+page.svelte';

const state = vi.hoisted(() => ({ params: {} as Record<string, string> }));
vi.mock('$app/state', () => ({
	page: {
		get params() {
			return state.params;
		},
		url: new URL('http://app/')
	}
}));
const goto = vi.hoisted(() => vi.fn());
vi.mock('$app/navigation', () => ({ goto }));

// e1, edited twice: created, then its body changed, then its status.
const history = {
	entry: 'e1',
	versions: [
		{
			version: 1,
			written_at: '2026-11-28T00:00:00.000Z',
			session: 's1',
			changed: ['created'],
			reason: null
		},
		{
			version: 2,
			written_at: '2026-11-28T01:00:00.000Z',
			session: 's1',
			changed: ['body'],
			reason: null
		},
		{
			version: 3,
			written_at: '2026-11-28T02:00:00.000Z',
			session: 's2',
			changed: ['status', 'status_group'],
			reason: null
		}
	]
};

const context = () =>
	workspaceContext({
		value: {
			workspace: { name: 'ws', repo_root: null, created_at: '', last_activity_at: null },
			sessions: testSessions,
			workflows: testWorkflows,
			reference: 'orcnotes://ws'
		}
	});

describe('Given an entry edited twice', () => {
	afterEach(() => clearMocks());

	describe('When its versions are listed', () => {
		beforeEach(() => {
			render(VersionList, { workspace: 'ws', entry: 'e1', versions: history.versions, current: 3 });
		});

		it('Then versions 1 to 3 appear, newest first', () => {
			expect(screen.getAllByRole('link', { name: /^v\d$/ }).map((a) => a.textContent)).toEqual([
				'v3',
				'v2',
				'v1'
			]);
		});

		it("Then v3's session links to its Overview", () => {
			const v3 = screen.getByRole('link', { name: 'v3' }).closest('li')!;

			expect(within(v3).getByRole('link', { name: 's2' }).getAttribute('href')).toBe(
				'/w/ws/session/s2/overview'
			);
		});

		it('Then each version shows its session and changed fields', () => {
			const v3 = screen.getByRole('link', { name: 'v3' }).closest('li')!;

			expect(v3.textContent).toMatch(/status, status group.*s2/);
		});
	});

	describe('When version 1 is shown', () => {
		beforeEach(async () => {
			state.params = { workspace: 'ws', entry: 'e1', n: '1' };
			mockBackend({
				version: () => ({
					version: {
						entry: 'e1',
						version: 1,
						written_at: '2026-11-28T00:00:00.000Z',
						session: 's1',
						changed: ['created'],
						snapshot: {
							title: 'Ship it',
							body: 'The original body.',
							workflow: 'work',
							status: 'todo',
							status_group: 'todo',
							needs_human: false,
							session: 's1',
							parent: null,
							blocked_by: [],
							related_to: [],
							deleted: false,
							has_human_note: false
						}
					}
				}),
				human_note: () => ({ entry: 'e1', version: 1, human_note: null }),
				history: () => history
			});
			render(VersionPage, { context: context() });
			await settle();
			flushSync();
		});

		it('Then it shows its original body', () => {
			expect(screen.getByText('The original body.')).toBeTruthy();
		});
	});

	describe('When a version that is not a whole number is asked for', () => {
		let backend: Backend;

		beforeEach(async () => {
			state.params = { workspace: 'ws', entry: 'e1', n: 'abc' };
			backend = mockBackend({ history: () => history });
			render(VersionPage, { context: context() });
			await settle();
			flushSync();
		});

		it('Then it says there is no such version, asks the core nothing, and offers no link to copy', () => {
			expect([
				screen.getByText('No version abc of e1.') !== null,
				backend.calls.filter((c) => c.command === 'version').length,
				currentView.target
			]).toEqual([true, 0, null]);
		});
	});

	describe('When version 1 is compared with version 3', () => {
		beforeEach(async () => {
			state.params = { workspace: 'ws', entry: 'e1', range: '1..3' };
			mockBackend({
				compare: () => ({
					diff: {
						entry: 'e1',
						from: 1,
						to: 3,
						fields: [{ field: 'status', before: 'todo', after: 'doing' }],
						body_diff:
							'--- version 1\n+++ version 3\n@@ -1 +1 @@\n-The original body.\n+The new body.\n',
						human_note_diff: null
					}
				}),
				history: () => history
			});
			render(ComparePage, { context: context() });
			await settle();
			flushSync();
		});

		it('Then it shows the changed fields', () => {
			const row = within(screen.getByRole('table')).getByText('status').closest('tr')!;

			expect(row.textContent).toBe('statustododoing');
		});

		it("Then it shows the body's changed lines", () => {
			const diff = screen.getByRole('list', { name: 'Agent notes changes' });

			expect(diff.textContent?.replace(/\s+/g, ' ')).toMatch(
				/Removed: The original body\..*Added: The new body\./
			);
		});
	});
});

// A link without a machine means the machine whose text it's in (issue #325).
describe("Given version 1 of Omarchy's e1, whose agent notes link to e2 without a machine", () => {
	beforeEach(async () => {
		goto.mockReset();
		state.params = { workspace: 'ws@id-omarchy', entry: 'e1', n: '1' };
		mockBackend({
			version: () => ({
				version: {
					entry: 'e1',
					version: 1,
					written_at: '2026-11-28T00:00:00.000Z',
					session: 's1',
					changed: ['created'],
					snapshot: {
						title: 'Ship it',
						body: 'See [the work](orcnotes://ws/entry/e2).',
						workflow: 'work',
						status: 'todo',
						status_group: 'todo',
						needs_human: false
					}
				}
			}),
			human_note: () => ({ entry: 'e1', version: 1, human_note: null }),
			history: () => history,
			resolve_reference: resolveWhereWritten
		});
		render(VersionPage, { context: context() });
		await settle();
		flushSync();
	});

	afterEach(() => clearMocks());

	it('When the link is followed, then it opens on Omarchy', async () => {
		await userEvent.click(screen.getByRole('link', { name: 'the work' }));
		await settle();

		expect(goto.mock.calls.map(([route]) => route)).toEqual(['/m/id-omarchy/w/ws/entry/e2']);
	});
});
