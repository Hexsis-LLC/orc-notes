import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { api, setDeleteFollower } from './commands';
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
			setDeleteFollower((error) => followed.push(String(error.details?.workspace)));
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
			setDeleteFollower((_, machine) => machines.push(machine));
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
});
