import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { goto } from '$app/navigation';
import { settle } from '$lib/testing/entries';
import { listenForDeepLinks } from './deep-links';

vi.mock('$app/navigation', () => ({ goto: vi.fn() }));

describe('Given the app launched from orcnotes://ws/entry/e1', () => {
	let stop: () => void;

	beforeEach(async () => {
		mockIPC(
			(command, args) => {
				if (command === 'plugin:deep-link|get_current') return ['orcnotes://ws/entry/e1'];
				if (command === 'resolve_reference') {
					const reference = (args as { reference: string }).reference;
					return { route: reference === 'orcnotes://ws/entry/e1' ? '/w/ws/entry/e1' : '/' };
				}
				return null;
			},
			{ shouldMockEvents: true }
		);
		stop = listenForDeepLinks();
		await settle();
	});

	afterEach(() => {
		stop();
		clearMocks();
		vi.mocked(goto).mockClear();
	});

	describe('When deep links start being listened for', () => {
		it("Then the app opens the launch reference's route", () => {
			expect(vi.mocked(goto).mock.calls.map((call) => call[0])).toEqual(['/w/ws/entry/e1']);
		});
	});
});
