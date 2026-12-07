// The sample data's counts agree wherever they show (review round 2 of #139,
// M2): a card's and its sidebar row's Waiting on you, the queue's and the
// badge's, and the list's for each machine's workspace.
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { api } from '$lib/api';
import { clearMocks } from '$lib/api/testing';
import { keyFor } from '$lib/nav/machine';
import { installFixtures } from './index';

describe('Given the sample data', () => {
	beforeEach(() => installFixtures());
	afterEach(() => clearMocks());

	describe('When the cards and Waiting on you are read', () => {
		it("Then each card's count is its group's in Waiting on you", async () => {
			const [{ workspaces }, waiting] = await Promise.all([api.workspaces(), api.waitingOnYou()]);

			const byCard = Object.fromEntries(workspaces.map((w) => [keyFor(w), w.waiting_on_human]));
			const byGroup = Object.fromEntries(
				workspaces.map((w) => [
					keyFor(w),
					waiting.workspaces.find((g) => keyFor(g) === keyFor(w))?.entries.length ?? 0
				])
			);
			expect(byGroup).toEqual(byCard);
		});

		it('Then the total is every card count added up', async () => {
			const [{ workspaces }, waiting] = await Promise.all([api.workspaces(), api.waitingOnYou()]);

			expect(waiting.total).toBe(workspaces.reduce((n, w) => n + w.waiting_on_human, 0));
		});
	});

	describe("When each card's workspace lists what needs you", () => {
		it("Then each list holds as many as the card's count", async () => {
			const { workspaces } = await api.workspaces();

			const listed = await Promise.all(
				workspaces.map(async (w) => [
					keyFor(w),
					(await api.entries(keyFor(w), { needs_human: true })).entries.length
				])
			);
			expect(Object.fromEntries(listed)).toEqual(
				Object.fromEntries(workspaces.map((w) => [keyFor(w), w.waiting_on_human]))
			);
		});
	});
});
