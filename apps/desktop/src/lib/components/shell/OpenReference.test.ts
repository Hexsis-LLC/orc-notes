import { render, screen } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { flushSync } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { installFixtures } from '$lib/api/fixtures/index';
import { omarchyMachine } from '$lib/api/fixtures/data';
import { clearMocks, mockBackend } from '$lib/api/testing';
import { toasts } from '$lib/nav/toasts.svelte';
import OpenReference from './OpenReference.svelte';

const goto = vi.hoisted(() => vi.fn());
vi.mock('$app/navigation', () => ({ goto }));

async function settle(): Promise<void> {
	for (let i = 0; i < 5; i++) await new Promise((resolve) => setTimeout(resolve, 0));
	flushSync();
}

async function open(text: string): Promise<void> {
	const field = screen.getByRole('textbox', { name: 'Open reference' });
	await userEvent.type(field, `${text}{Enter}`);
	await settle();
}

describe('Given the Open reference field', () => {
	beforeEach(() => {
		goto.mockReset();
		mockBackend({
			resolve_reference: ({ reference }) => {
				if (reference === 'orcnotes://orc-notes/entry/e12') {
					return { route: '/w/orc-notes/entry/e12' };
				}
				throw {
					code: 'INVALID_REFERENCE',
					message: `'${String(reference)}' isn't a valid reference: it must start with orcnotes://`,
					details: null
				};
			}
		});
		render(OpenReference);
	});

	afterEach(() => {
		clearMocks();
		toasts.clear();
	});

	describe('When a valid reference is opened', () => {
		beforeEach(() => open('orcnotes://orc-notes/entry/e12'));

		it('Then the app goes to its route', () => {
			expect(goto).toHaveBeenCalledWith('/w/orc-notes/entry/e12');
		});
	});

	describe('When a malformed reference is opened', () => {
		beforeEach(() => open('https://example.com'));

		it("Then a message says why it can't open", () => {
			expect(screen.getByRole('alert').textContent).toContain("isn't a valid reference");
		});

		it('Then a toast says it in the error style too', () => {
			expect(toasts.items.map((t) => [t.tone, t.text])).toEqual([
				[
					'error',
					"Couldn't open https://example.com: 'https://example.com' isn't a valid reference: it must start with orcnotes://"
				]
			]);
		});

		it('Then the current view stays', () => {
			expect(goto).not.toHaveBeenCalled();
		});
	});
});

describe('Given the field and a focus request', () => {
	it('When the request arrives, then the field takes focus', async () => {
		const view = render(OpenReference, { focusRequest: 0 });
		await view.rerender({ focusRequest: 1 });
		flushSync();

		expect(document.activeElement).toBe(screen.getByRole('textbox', { name: 'Open reference' }));
	});
});

// The reference the Instructions screen's Copy link gives for Omarchy's
// harness instruction (sync-service FR-030).
describe("Given Omarchy's harness instruction i20 in the sample data", () => {
	beforeEach(() => {
		goto.mockReset();
		installFixtures();
		render(OpenReference);
	});

	afterEach(() => {
		clearMocks();
		toasts.clear();
	});

	describe('When its reference is opened', () => {
		beforeEach(() => open('orcnotes://Omarchy@/instruction/i20'));

		it('Then Instructions opens focused on it, by machine and ID', () => {
			expect(goto).toHaveBeenCalledWith(`/instructions?focus=${omarchyMachine.id}:i20`);
		});
	});
});
