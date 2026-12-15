// A deadline on screen counts on with the app's clock (wake-triggers-deadlines
// FR-027): one that passes while it shows reads as passed at the next tick.
import { render } from '@testing-library/svelte';
import { flushSync } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import Deadline from './Deadline.svelte';

const shown = () => document.querySelector<HTMLElement>('.deadline')!;

describe('Given a near deadline 20 seconds away on screen', () => {
	beforeEach(() => {
		vi.useFakeTimers();
		render(Deadline, {
			props: { at: new Date(Date.now() + 20_000).toISOString(), state: 'near' }
		});
		flushSync();
	});
	afterEach(() => vi.useRealTimers());

	describe("When the app's clock ticks, 30 seconds on", () => {
		beforeEach(async () => {
			await vi.advanceTimersByTimeAsync(30_000);
			flushSync();
		});

		it('Then it reads overdue, marked passed', () => {
			expect([shown().firstChild!.textContent, shown().dataset.state]).toEqual([
				'Overdue by under a minute',
				'passed'
			]);
		});
	});
});
