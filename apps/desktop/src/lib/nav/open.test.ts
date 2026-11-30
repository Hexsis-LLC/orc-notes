import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { goto } from '$app/navigation';
import { forgetOldLinkExplained, openReference } from './open';
import { toasts } from './toasts.svelte';

vi.mock('$app/navigation', () => ({ goto: vi.fn() }));

/** Resolves every reference to the route of its entry, as the core would. */
function mockCore({ clipboard = 'works' }: { clipboard?: 'works' | 'refuses' } = {}) {
	mockIPC((command, args) => {
		if (command === 'resolve_reference') {
			const reference = (args as { reference: string }).reference;
			return { route: `/w/${reference.slice('orcnotes://'.length)}` };
		}
		if (command === 'plugin:clipboard-manager|write_text' && clipboard === 'refuses') {
			throw 'the clipboard is unavailable';
		}
		return null;
	});
}

function toastTexts(): string[] {
	return toasts.items.map((toast) => toast.text);
}

beforeEach(() => {
	toasts.clear();
	forgetOldLinkExplained();
});

afterEach(() => {
	clearMocks();
	vi.mocked(goto).mockClear();
	toasts.clear();
});

// Stored text keeps old links for good, so the toast explains them once a
// run, not on every one (review A).
describe('Given an old link already opened in this run', () => {
	beforeEach(async () => {
		mockCore();
		await openReference('ornotes://ws/entry/e1');
		toasts.clear();
	});

	describe('When a second old link opens', () => {
		beforeEach(async () => {
			await openReference('ornotes://ws/entry/e2');
		});

		it('Then it opens the same place under orcnotes://', () => {
			expect(vi.mocked(goto).mock.calls.at(-1)?.[0]).toBe('/w/ws/entry/e2');
		});

		it('Then no new toast shows', () => {
			expect(toastTexts()).toEqual([]);
		});
	});
});

describe('Given a clipboard that refuses to be written', () => {
	beforeEach(async () => {
		mockCore({ clipboard: 'refuses' });
		await openReference('ornotes://ws/entry/e1');
	});

	describe("When the old-link toast's Copy new link is chosen", () => {
		beforeEach(async () => {
			await toasts.items.find((toast) => toast.action)?.action?.run();
		});

		it("Then an error toast says the link couldn't be copied, and why", () => {
			expect(toastTexts()).toContain("Couldn't copy the link: the clipboard is unavailable");
		});
	});
});
