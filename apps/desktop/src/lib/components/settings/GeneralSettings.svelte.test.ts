import { render, screen } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { emit } from '@tauri-apps/api/event';
import { flushSync } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { CloseBehaviour } from '$lib/api';
import { clearMocks, mockBackend, type Backend } from '$lib/api/testing';
import { toasts } from '$lib/nav/toasts.svelte';
import { setPlatform } from '$lib/platform';
import { settle } from '$lib/testing/entries';
import GeneralSettings from './GeneralSettings.svelte';

describe('Given Settings › General on macOS with closing set to ask', () => {
	let backend: Backend;
	let stored: { on_close: CloseBehaviour };

	beforeEach(async () => {
		stored = { on_close: 'ask' };
		backend = backendStoring(stored, true);
		await show();
	});

	afterEach(() => {
		vi.restoreAllMocks();
		clearMocks();
	});

	it('Then the row offers the three close behaviours', () => {
		expect(optionLabels()).toEqual([
			'Ask every time',
			'Keep running in the menu bar',
			'Quit Orc Notes'
		]);
	});

	it('Then Ask every time is selected', () => {
		expect(select().value).toBe('ask');
	});

	it('Then the row says what it covers, with the macOS shortcuts', () => {
		expect(rowText()).toContain('What the close button and ⌘W do. ⌘Q always quits.');
	});

	it('Then the row has no note about the tray', () => {
		expect(rowText()).not.toContain('No bar is showing the tray icon');
	});

	describe('When Keep running in the menu bar is chosen', () => {
		beforeEach(async () => {
			vi.spyOn(toasts, 'show');
			await userEvent.selectOptions(select(), 'keep_running');
			await settle();
			flushSync();
		});

		it('Then it stores keep_running', () => {
			expect(
				backend.calls.filter((c) => c.command === 'set_close_behaviour').map((c) => c.args)
			).toEqual([{ on_close: 'keep_running' }]);
		});

		it('Then a toast confirms it', () => {
			expect(toasts.show).toHaveBeenCalledWith('Closing the window now keeps Orc Notes running');
		});

		it('Then the row shows the stored choice', () => {
			expect(select().value).toBe('keep_running');
		});
	});

	it("When the prompt's Don't ask again changes it, then the row follows", async () => {
		stored.on_close = 'quit';
		await emit('close-behaviour-changed');
		await settle();
		flushSync();

		expect(select().value).toBe('quit');
	});
});

describe('Given Settings › General and a change that fails', () => {
	beforeEach(async () => {
		mockBackend({
			close_behaviour: () => ({ on_close: 'ask', can_keep_running: true }),
			set_close_behaviour: () => {
				throw { code: 'INTERNAL', message: 'the disk is full', details: null };
			}
		});
		await show();
	});

	afterEach(() => {
		vi.restoreAllMocks();
		clearMocks();
	});

	describe('When Quit is chosen', () => {
		beforeEach(async () => {
			vi.spyOn(toasts, 'error');
			await userEvent.selectOptions(select(), 'quit');
			await settle();
			flushSync();
		});

		it('Then a toast says why', () => {
			expect(toasts.error).toHaveBeenCalledWith(
				"Couldn't change what closing the window does: the disk is full"
			);
		});

		it('Then the row goes back to the stored choice', () => {
			expect(select().value).toBe('ask');
		});
	});
});

describe('Given Settings › General on Linux with a bar showing the tray icon', () => {
	beforeEach(async () => {
		setPlatform('linux');
		backendStoring({ on_close: 'ask' }, true);
		await show();
	});

	afterEach(() => {
		setPlatform('macos');
		clearMocks();
	});

	it('Then Keep running names the tray', () => {
		expect(optionLabels()).toContain('Keep running in the tray');
	});

	it('Then the row says what it covers, with the Linux shortcuts', () => {
		expect(rowText()).toContain('What closing the window and Ctrl+W do. Ctrl+Q always quits.');
	});

	it('Then the row has no note about the tray', () => {
		expect(rowText()).not.toContain('No bar is showing the tray icon');
	});
});

describe('Given Settings › General on Linux with no bar showing the tray icon', () => {
	beforeEach(async () => {
		setPlatform('linux');
		backendStoring({ on_close: 'keep_running' }, false);
		await show();
	});

	afterEach(() => {
		setPlatform('macos');
		clearMocks();
	});

	it('Then the row says closing quits until a bar shows the icon', () => {
		expect(rowText()).toContain(
			'No bar is showing the tray icon, so closing the window quits Orc Notes. This setting applies once one does.'
		);
	});

	it('Then the stored choice stays selected', () => {
		expect(select().value).toBe('keep_running');
	});
});

/** A backend that stores the close behaviour in `stored`. */
function backendStoring(stored: { on_close: CloseBehaviour }, canKeepRunning: boolean): Backend {
	return mockBackend({
		close_behaviour: () => ({ on_close: stored.on_close, can_keep_running: canKeepRunning }),
		set_close_behaviour: ({ on_close }) => {
			stored.on_close = on_close as CloseBehaviour;
			return { on_close: stored.on_close, can_keep_running: canKeepRunning };
		}
	});
}

async function show() {
	render(GeneralSettings);
	await settle();
	flushSync();
}

const select = () =>
	screen.getByRole('combobox', { name: 'Closing the window' }) as HTMLSelectElement;

/** The row's text, its whitespace collapsed as a browser shows it. */
const rowText = () => select().closest('.row')!.textContent!.replace(/\s+/g, ' ');

const optionLabels = () => Array.from(select().options).map((o) => o.textContent?.trim());
