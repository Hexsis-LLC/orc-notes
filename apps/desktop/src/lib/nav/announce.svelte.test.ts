import { flushSync } from 'svelte';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { announceCountChanges, announcements } from './announce.svelte';

describe('Given a count that announces its changes', () => {
	let count = $state<number | undefined>(undefined);
	let stop: () => void;

	beforeEach(() => {
		count = undefined;
		stop = $effect.root(() =>
			announceCountChanges(
				() => count,
				(n) => `${n} waiting on you`
			)
		);
		flushSync();
	});

	afterEach(() => stop());

	describe('When it is first read', () => {
		beforeEach(async () => {
			count = 2;
			flushSync();
			await Promise.resolve();
		});

		it('Then nothing is announced', () => {
			expect(announcements.message).toBe('');
		});
	});

	describe('When it changes after its first read', () => {
		beforeEach(async () => {
			count = 2;
			flushSync();
			count = 3;
			flushSync();
			await Promise.resolve();
		});

		it('Then the new count is announced', () => {
			expect(announcements.message).toBe('3 waiting on you');
		});
	});
});
