import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { api, setRenameFollower } from './commands';
import type { ApiError } from './errors';
import { clearMocks, mockBackend } from './testing';

describe('Given the typed client (workspace-rename FR-018, FR-019)', () => {
	afterEach(() => {
		clearMocks();
		setRenameFollower(null);
		localStorage.clear();
	});

	describe('When any command answers a former name', () => {
		let followed: ApiError[];
		let rejected: unknown;

		beforeEach(async () => {
			followed = [];
			setRenameFollower((error) => followed.push(error));
			mockBackend({
				entries: () => {
					throw {
						code: 'WORKSPACE_RENAMED',
						message: "the workspace 'ws' is now named 'renamed'",
						details: { workspace: 'ws', now: 'renamed', renamed_at: 't' }
					};
				}
			});
			rejected = await api.entries('ws', {}).catch((reason) => reason);
		});

		it('Then the one follower gets the refusal', () => {
			expect(followed.map((error) => error.details?.now)).toEqual(['renamed']);
		});

		it('Then the command still rejects with it', () => {
			expect((rejected as ApiError).code).toBe('WORKSPACE_RENAMED');
		});
	});

	// sync-service FR-030: the follower learns whose workspace was renamed.
	describe("When a read of another machine's workspace answers a former name", () => {
		let machines: (string | null)[];

		beforeEach(async () => {
			machines = [];
			setRenameFollower((_, machine) => machines.push(machine));
			mockBackend({
				entries: () => {
					throw {
						code: 'WORKSPACE_RENAMED',
						message: "the workspace 'ws' is now named 'renamed'",
						details: { workspace: 'ws', now: 'renamed', renamed_at: 't' }
					};
				}
			});
			await api.entries('ws@id-omarchy', {}).catch(() => null);
		});

		it('Then the follower gets that machine', () => {
			expect(machines).toEqual(['id-omarchy']);
		});
	});

	describe('When the workspaces read gives a card with former names', () => {
		beforeEach(async () => {
			localStorage.setItem('orcnotes.view.ws', 'kanban');
			mockBackend({
				workspaces: () => ({
					workspaces: [
						{
							name: 'renamed',
							repo_root: null,
							created_at: 't',
							last_activity_at: null,
							idle_after: null,
							open_sessions: 0,
							waiting_on_human: 0,
							reference: 'orcnotes://renamed',
							former_names: ['ws']
						}
					]
				})
			});
			await api.workspaces();
		});

		it('Then the view remembered for a former name moves to the new one', () => {
			expect([
				localStorage.getItem('orcnotes.view.renamed'),
				localStorage.getItem('orcnotes.view.ws')
			]).toEqual(['kanban', null]);
		});
	});

	describe('When a workspace is gone from the list with no former names naming it', () => {
		beforeEach(async () => {
			localStorage.setItem('orcnotes.view.ws', 'map');
			mockBackend({ workspaces: () => ({ workspaces: [] }) });
			await api.workspaces();
		});

		it('Then its remembered view stays, since only a rename moves it', () => {
			expect(localStorage.getItem('orcnotes.view.ws')).toBe('map');
		});
	});

	// The refusal doesn't say whose workspace the reference named, so the
	// router follows it (open.ts, issue #327).
	describe('When a reference answers a former name', () => {
		it('Then the follower is not called', async () => {
			const followed = vi.fn();
			setRenameFollower(followed);
			mockBackend({
				resolve_reference: () => {
					throw {
						code: 'WORKSPACE_RENAMED',
						message: "the workspace 'ws' is now named 'renamed'",
						details: { workspace: 'ws', now: 'renamed', renamed_at: 't' }
					};
				}
			});
			await api.resolveReference('orcnotes://omarchy@ws').catch(() => null);
			expect(followed).not.toHaveBeenCalled();
		});
	});

	describe('When another command fails', () => {
		it('Then the follower is not called', async () => {
			const followed = vi.fn();
			setRenameFollower(followed);
			mockBackend({
				entries: () => {
					throw { code: 'ENTRY_NOT_FOUND', message: 'no entry', details: null };
				}
			});
			await api.entries('ws', {}).catch(() => {});
			expect(followed).not.toHaveBeenCalled();
		});
	});
});
