import { render, screen } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { emit } from '@tauri-apps/api/event';
import { flushSync } from 'svelte';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { clearMocks, mockBackend, type Backend } from '$lib/api/testing';
import { setPlatform } from '$lib/platform';
import { settle } from '$lib/testing/entries';
import ClosePrompt from './ClosePrompt.svelte';

describe('Given the close prompt on macOS', () => {
	let backend: Backend;

	beforeEach(async () => {
		backend = backendAnswering();
		await show();
	});

	afterEach(() => clearMocks());

	it('Then no prompt shows before the window is closed', () => {
		expect(screen.queryByRole('dialog')).toBeNull();
	});

	describe('When the window is closed', () => {
		beforeEach(async () => {
			await requestClose();
		});

		it('Then the prompt asks whether to keep Orc Notes running', () => {
			expect(screen.getByRole('dialog', { name: 'Keep Orc Notes running?' })).toBeTruthy();
		});

		it('Then it says Orc Notes keeps running in the menu bar', () => {
			expect(screen.getByRole('dialog').textContent).toContain(
				'Orc Notes can keep running in the menu bar, where its icon opens this window again, or quit.'
			);
		});

		it('Then Keep running has focus', () => {
			expect(document.activeElement).toBe(screen.getByRole('button', { name: 'Keep running' }));
		});

		it("Then Don't ask again starts unchecked", () => {
			expect(dontAskAgain().checked).toBe(false);
		});

		it("Then Don't ask again is described by where to change it", () => {
			expect(dontAskAgain().getAttribute('aria-describedby')).toBe('close-prompt-hint');
			expect(document.getElementById('close-prompt-hint')?.textContent).toBe(
				'Change this in Settings › General.'
			);
		});
	});

	describe('When the window is closed and Keep running is pressed', () => {
		beforeEach(async () => {
			await requestClose();
			await userEvent.click(screen.getByRole('button', { name: 'Keep running' }));
			await settle();
		});

		it('Then it answers keep_running without remembering it', () => {
			expect(answers(backend)).toEqual([{ choice: 'keep_running', remember: false }]);
		});

		it('Then the prompt closes', () => {
			expect(screen.queryByRole('dialog')).toBeNull();
		});
	});

	it("When Don't ask again is checked and Quit is pressed, then it answers quit and remembers it", async () => {
		await requestClose();
		await userEvent.click(dontAskAgain());
		await userEvent.click(screen.getByRole('button', { name: 'Quit' }));
		await settle();

		expect(answers(backend)).toEqual([{ choice: 'quit', remember: true }]);
	});

	describe('When the window is closed and Cancel is pressed', () => {
		beforeEach(async () => {
			await requestClose();
			await userEvent.click(screen.getByRole('button', { name: 'Cancel' }));
			await settle();
		});

		it('Then the prompt closes', () => {
			expect(screen.queryByRole('dialog')).toBeNull();
		});

		it('Then it calls nothing', () => {
			expect(backend.calls).toEqual([]);
		});
	});

	describe('When the window is closed and Escape is pressed', () => {
		let reachedBehind: boolean;

		beforeEach(async () => {
			reachedBehind = false;
			const behind = () => (reachedBehind = true);
			window.addEventListener('keydown', behind);
			await requestClose();
			// A browser closes a modal dialog on Escape; jsdom doesn't, so the
			// keydown is sent and the close done as the browser would.
			const dialog = screen.getByRole('dialog') as HTMLDialogElement;
			dialog.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
			dialog.close();
			await settle();
			window.removeEventListener('keydown', behind);
		});

		it('Then the prompt closes', () => {
			expect(screen.queryByRole('dialog')).toBeNull();
		});

		it('Then it calls nothing', () => {
			expect(backend.calls).toEqual([]);
		});

		it('Then the Escape never reaches the view behind', () => {
			expect(reachedBehind).toBe(false);
		});
	});

	describe('When the window is closed twice', () => {
		beforeEach(async () => {
			await requestClose();
			await requestClose();
		});

		it('Then one prompt shows', () => {
			expect(screen.getAllByRole('dialog')).toHaveLength(1);
		});

		it('Then Keep running has focus', () => {
			expect(document.activeElement).toBe(screen.getByRole('button', { name: 'Keep running' }));
		});
	});

	it("When the prompt is answered, then closing again shows Don't ask again unchecked", async () => {
		await requestClose();
		await userEvent.click(dontAskAgain());
		await userEvent.click(screen.getByRole('button', { name: 'Cancel' }));
		await settle();
		await requestClose();

		expect(dontAskAgain().checked).toBe(false);
	});
});

describe('Given the close prompt and an answer that fails', () => {
	beforeEach(async () => {
		mockBackend({
			answer_close: () => {
				throw { code: 'INTERNAL', message: 'the window is gone', details: null };
			}
		});
		await show();
	});

	afterEach(() => clearMocks());

	describe('When Keep running is pressed', () => {
		beforeEach(async () => {
			await requestClose();
			await userEvent.click(screen.getByRole('button', { name: 'Keep running' }));
			await settle();
		});

		it('Then the prompt stays open', () => {
			expect(screen.getByRole('dialog')).toBeTruthy();
		});

		it('Then the prompt says why, inside it', () => {
			expect(screen.getByRole('alert').textContent).toBe(
				"Couldn't close the window: the window is gone"
			);
		});
	});
});

describe('Given the close prompt on Linux', () => {
	beforeEach(async () => {
		setPlatform('linux');
		backendAnswering();
		await show();
	});

	afterEach(() => {
		setPlatform('macos');
		clearMocks();
	});

	it('When the window is closed, then it says Orc Notes keeps running in the tray', async () => {
		await requestClose();

		expect(screen.getByRole('dialog').textContent).toContain(
			'Orc Notes can keep running in the tray, where its icon opens this window again, or quit.'
		);
	});
});

/** A backend whose answer_close succeeds. */
function backendAnswering(): Backend {
	return mockBackend({ answer_close: ({ choice }) => choice });
}

async function show() {
	render(ClosePrompt);
	await settle();
	flushSync();
}

/** Closes the window, as the backend asks when the close behaviour is ask. */
async function requestClose() {
	await emit('close-requested');
	await settle();
	flushSync();
}

const dontAskAgain = () =>
	screen.getByRole('checkbox', { name: "Don't ask again" }) as HTMLInputElement;

/** Every answer_close the prompt sent, in order. */
const answers = (backend: Backend) =>
	backend.calls.filter((c) => c.command === 'answer_close').map((c) => c.args);
