// How long an entry has waited counts on with the app's clock
// (wake-triggers-deadlines FR-027).
import { render } from '@testing-library/svelte';
import { flushSync } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import WaitedFor from './WaitedFor.svelte';

const shown = () => document.querySelector('.waited')!.firstChild!.textContent;

describe('Given an entry that began waiting 59 minutes and 40 seconds ago, on screen', () => {
	beforeEach(() => {
		vi.useFakeTimers();
		render(WaitedFor, { props: { since: new Date(Date.now() - 3_580_000).toISOString() } });
		flushSync();
	});
	afterEach(() => vi.useRealTimers());

	describe("When the app's clock ticks, 30 seconds on", () => {
		beforeEach(async () => {
			await vi.advanceTimersByTimeAsync(30_000);
			flushSync();
		});

		it('Then its age reads an hour', () => {
			expect(shown()).toBe('Waiting 1 hour');
		});
	});
});
