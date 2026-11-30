import { emit } from '@tauri-apps/api/event';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { settle } from '$lib/testing/entries';
import { listenForMenu } from './menu';

describe('Given the app menu being listened for', () => {
	const actions = {
		about: vi.fn(),
		settings: vi.fn(),
		'open-reference': vi.fn(),
		'copy-link': vi.fn()
	};
	let stop: () => void;

	beforeEach(async () => {
		mockIPC(() => null, { shouldMockEvents: true });
		stop = listenForMenu(actions);
		await settle();
	});

	afterEach(() => {
		stop();
		clearMocks();
		Object.values(actions).forEach((action) => action.mockClear());
	});

	describe('When Copy Link is chosen', () => {
		beforeEach(async () => {
			await emit('menu', { item: 'copy-link' });
			await settle();
		});

		it('Then only the copy-link action runs', () => {
			expect([
				actions.about.mock.calls.length,
				actions['open-reference'].mock.calls.length,
				actions['copy-link'].mock.calls.length
			]).toEqual([0, 0, 1]);
		});
	});
});
