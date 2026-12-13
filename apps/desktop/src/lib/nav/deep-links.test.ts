import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { goto } from '$app/navigation';
import { settle } from '$lib/testing/entries';
import { listenForDeepLinks } from './deep-links';
import { forgetOldLinkExplained } from './open';
import { toasts } from './toasts.svelte';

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

describe('Given the app launched from an old OR Notes link, ornotes://ws/entry/e1', () => {
	let stop: () => void;
	const copied: string[] = [];

	beforeEach(async () => {
		toasts.clear();
		forgetOldLinkExplained();
		mockIPC(
			(command, args) => {
				if (command === 'plugin:deep-link|get_current') return ['ornotes://ws/entry/e1'];
				if (command === 'resolve_reference') {
					const reference = (args as { reference: string }).reference;
					return { route: reference === 'orcnotes://ws/entry/e1' ? '/w/ws/entry/e1' : '/' };
				}
				if (command === 'plugin:clipboard-manager|write_text') {
					copied.push((args as { text: string }).text);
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
		toasts.clear();
		copied.length = 0;
	});

	describe('When deep links start being listened for', () => {
		it('Then the app opens the route of the same place under orcnotes://', () => {
			expect(vi.mocked(goto).mock.calls.map((call) => call[0])).toEqual(['/w/ws/entry/e1']);
		});

		it('Then a toast says links now start orcnotes://', () => {
			expect(toasts.items.map((toast) => toast.text)).toContainEqual(
				expect.stringContaining('orcnotes://')
			);
		});
	});

	describe("When the toast's Copy new link is chosen", () => {
		it('Then the rewritten link is copied', async () => {
			const toast = toasts.items.find((item) => item.actions.length > 0);
			await toast?.actions[0].run();
			expect(copied).toEqual(['orcnotes://ws/entry/e1']);
		});
	});
});

describe('Given the app launched from orcnotes://app/update, as `orcnotes update` opens it', () => {
	let stop: () => void;
	const resolved: string[] = [];

	beforeEach(async () => {
		mockIPC(
			(command, args) => {
				if (command === 'plugin:deep-link|get_current') return ['orcnotes://app/update'];
				if (command === 'resolve_reference') {
					resolved.push((args as { reference: string }).reference);
					return { route: '/' };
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
		resolved.length = 0;
	});

	describe('When deep links start being listened for', () => {
		it('Then Settings opens at Updates, asked to install the update', () => {
			expect(vi.mocked(goto).mock.calls.map((call) => [call[0], call[1]])).toEqual([
				['/about', { state: { section: 'updates', update: true } }]
			]);
		});

		it("Then it isn't routed as a reference", () => {
			expect(resolved).toEqual([]);
		});
	});
});

describe('Given the app launched from orcnotes://update, the reference of a workspace named update', () => {
	let stop: () => void;

	beforeEach(async () => {
		mockIPC(
			(command, args) => {
				if (command === 'plugin:deep-link|get_current') return ['orcnotes://update'];
				if (command === 'resolve_reference') {
					const reference = (args as { reference: string }).reference;
					return { route: reference === 'orcnotes://update' ? '/w/update' : '/' };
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
		it('Then the workspace opens', () => {
			expect(vi.mocked(goto).mock.calls.map((call) => call[0])).toEqual(['/w/update']);
		});
	});
});
