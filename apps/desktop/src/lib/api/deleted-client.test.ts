import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { api, setDeleteFollower } from './commands';
import type { ApiError } from './errors';
import { clearMocks, mockBackend } from './testing';

const deleted = {
	code: 'WORKSPACE_DELETED',
	message: "The user deleted the workspace 'ws' on 2026-12-08.",
	details: { workspace: 'ws', deleted_at: '2026-12-08T10:00:00.000Z' }
};

describe('Given the typed client (workspace-delete FR-020)', () => {
	afterEach(() => {
		clearMocks();
		setDeleteFollower(null);
	});

	describe('When any command answers a deleted workspace', () => {
		let followed: string[];

		beforeEach(async () => {
			followed = [];
			setDeleteFollower((error) => {
				followed.push(String(error.details?.workspace));
				return false;
			});
			mockBackend({
				entries: () => {
					throw deleted;
				}
			});
			await api.entries('ws', {}).catch(() => null);
		});

		it('Then the one follower gets the refusal', () => {
			expect(followed).toEqual(['ws']);
		});
	});

	describe("When a read of another machine's workspace answers a deleted workspace", () => {
		let machines: (string | null)[];

		beforeEach(async () => {
			machines = [];
			setDeleteFollower((_, machine) => {
				machines.push(machine);
				return false;
			});
			mockBackend({
				entries: () => {
					throw deleted;
				}
			});
			await api.entries('ws@id-omarchy', {}).catch(() => null);
		});

		it('Then the follower gets that machine', () => {
			expect(machines).toEqual(['id-omarchy']);
		});
	});

	describe('When the follower left the route the refusal was for', () => {
		let refusal: unknown;

		beforeEach(async () => {
			setDeleteFollower(() => true);
			mockBackend({
				entries: () => {
					throw deleted;
				}
			});
			refusal = await api.entries('ws', {}).catch((reason: unknown) => reason);
		});

		it('Then the refusal is marked as followed', () => {
			expect((refusal as ApiError).followed).toBe(true);
		});
	});

	describe('When the follower stayed where it was', () => {
		let refusal: unknown;

		beforeEach(async () => {
			setDeleteFollower(() => false);
			mockBackend({
				entries: () => {
					throw deleted;
				}
			});
			refusal = await api.entries('ws', {}).catch((reason: unknown) => reason);
		});

		it('Then the refusal is not marked as followed', () => {
			expect((refusal as ApiError).followed).toBe(false);
		});
	});

	describe('When a reference is refused as deleted', () => {
		let followed: number;
		let refusal: unknown;

		beforeEach(async () => {
			followed = 0;
			setDeleteFollower(() => {
				followed += 1;
				return false;
			});
			// Only the qualified form is refused, so the refusal reached the client.
			mockBackend({
				resolve_reference: ({ reference }) => {
					if (reference === 'orcnotes://mac@ws') throw deleted;
					return { route: '/w/elsewhere' };
				}
			});
			refusal = await api.resolveReference('orcnotes://mac@ws').catch((reason: unknown) => reason);
		});

		it('Then it is refused as deleted', () => {
			expect((refusal as ApiError).code).toBe('WORKSPACE_DELETED');
		});

		it('Then the follower is left out, since the router follows it', () => {
			expect(followed).toBe(0);
		});
	});

	describe('When the list holds old renamed into ws, a name the record of deletions holds', () => {
		beforeEach(async () => {
			localStorage.setItem('orcnotes.view.ws', 'map');
			localStorage.setItem('orcnotes.view.old', 'kanban');
			mockBackend({
				workspaces: () => ({
					workspaces: [{ name: 'ws', former_names: ['old'], read_only: false, machine: null }],
					deleted: [{ workspace: 'ws', machine: null, deleted_at: '2026-12-08T10:00:00.000Z' }]
				})
			});
			await api.workspaces();
		});

		afterEach(() => localStorage.clear());

		it("Then ws opens in old's own view, not the deleted ws's", () => {
			expect(localStorage.getItem('orcnotes.view.ws')).toBe('kanban');
		});
	});
});
