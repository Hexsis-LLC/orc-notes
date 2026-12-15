// The sample data shows every park and deadline state the app draws
// (wake-triggers-deadlines FR-027, FR-028), so the screenshots and a dev run
// cover each.
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { api } from '$lib/api';
import { clearMocks } from '$lib/api/testing';
import { installFixtures } from './index';

describe("Given the sample data's orc-notes", () => {
	beforeEach(() => installFixtures());
	afterEach(() => clearMocks());

	describe('When its entries are read', () => {
		const read = () => api.entries('orc-notes', { all: true }).then((r) => r.entries);

		it('Then its deadlines cover every state', async () => {
			const states = new Set((await read()).map((e) => e.deadline_state).filter(Boolean));
			expect([...states].sort()).toEqual(['later', 'met', 'missed', 'near', 'passed']);
		});

		it('Then one entry is parked on a trigger, with a reason', async () => {
			const parked = (await read()).filter((e) => e.parked && e.wake_on && e.park_reason);
			expect(parked.map((e) => [e.id, e.wake_on?.entry])).toEqual([['e13', 'e12']]);
		});

		it('Then one entry is parked on a trigger alone, with no reason', async () => {
			const parked = (await read()).filter(
				(e) => e.parked && e.wake_on && !e.revisit_at && !e.park_reason
			);
			expect(parked.map((e) => [e.id, e.wake_on?.entry])).toEqual([['e15', 'e12']]);
		});

		it('Then one entry is parked until a time alone', async () => {
			const parked = (await read()).filter((e) => e.parked && e.revisit_at && !e.wake_on);
			expect(parked.map((e) => e.id)).toEqual(['e14']);
		});
	});

	describe('When Waiting on you is read', () => {
		it('Then each entry carries when it began waiting', async () => {
			const { workspaces } = await api.waitingOnYou();
			const since = workspaces.flatMap((g) => g.entries.map((e) => e.waiting_since));
			expect(since.every((s) => typeof s === 'string')).toBe(true);
		});
	});
});
