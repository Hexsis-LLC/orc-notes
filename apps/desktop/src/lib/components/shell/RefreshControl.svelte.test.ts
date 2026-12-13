import { render, screen } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { flushSync } from 'svelte';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { api, listenForMenuRefresh, live } from '$lib/api';
import { clearMocks, emitMenuRefresh, mockBackend, type Backend } from '$lib/api/testing';
import { announcements } from '$lib/nav/announce.svelte';
import { manualRefresh } from '$lib/nav/refresh.svelte';
import { toasts } from '$lib/nav/toasts.svelte';
import RefreshControl from './RefreshControl.svelte';

async function settle(): Promise<void> {
	for (let i = 0; i < 5; i++) await new Promise((resolve) => setTimeout(resolve, 0));
	flushSync();
}

const reads = (backend: Backend, command: string) =>
	backend.calls.filter((call) => call.command === command).length;

describe('Given a view reading the workspaces and Waiting on you', () => {
	let backend: Backend;
	let stop: () => void;

	beforeEach(async () => {
		backend = mockBackend({
			workspaces: () => ({ workspaces: [] }),
			waiting_on_you: () => ({ total: 0, workspaces: [] })
		});
		stop = $effect.root(() => {
			live(() => api.workspaces());
			live(() => api.waitingOnYou());
		});
		render(RefreshControl);
		await settle();
	});

	afterEach(async () => {
		stop();
		await settle();
		clearMocks();
		toasts.clear();
	});

	// The test run pins its time zone to Asia/Kolkata, UTC+5:30 (vite.config.ts).
	it("Then the toolbar's tooltip gives the last update's exact time with its zone offset", () => {
		const status = document.querySelector('.live') as HTMLElement;
		expect(status.title).toMatch(/^Updates live as agents write\. Last update .*GMT\+5:30$/);
	});

	describe('When the refresh button is pressed', () => {
		beforeEach(async () => {
			await userEvent.click(screen.getByRole('button', { name: 'Refresh ⌘R' }));
			await settle();
		});

		it('Then the workspaces are read again', () => {
			expect(reads(backend, 'workspaces')).toBe(2);
		});

		it('Then Waiting on you is read again', () => {
			expect(reads(backend, 'waiting_on_you')).toBe(2);
		});

		it('Then a toast says the view is up to date, announced politely', () => {
			expect([toasts.items.map((t) => t.text), announcements.message]).toEqual([
				['Up to date'],
				'Up to date'
			]);
		});

		it('Then the refresh has finished', () => {
			expect(manualRefresh.running).toBe(false);
		});
	});

	describe("When the app menu's Refresh fires", () => {
		let stopMenu: () => void;

		beforeEach(async () => {
			stopMenu = listenForMenuRefresh(() => void manualRefresh.run());
			await settle();
			await emitMenuRefresh();
			await settle();
		});

		afterEach(() => stopMenu());

		it('Then the view is read again', () => {
			expect(reads(backend, 'workspaces')).toBe(2);
		});
	});
});

describe('Given a view whose read fails when it is refreshed', () => {
	let stop: () => void;

	beforeEach(async () => {
		const backend = mockBackend({ workspaces: () => ({ workspaces: [] }) });
		stop = $effect.root(() => {
			live(() => api.workspaces());
		});
		render(RefreshControl);
		await settle();
		backend.set({
			workspaces: () => {
				throw { code: 'IO', message: 'the database is locked', details: null };
			}
		});
	});

	afterEach(async () => {
		stop();
		await settle();
		clearMocks();
		toasts.clear();
	});

	describe('When the refresh button is pressed', () => {
		beforeEach(async () => {
			await userEvent.click(screen.getByRole('button', { name: 'Refresh ⌘R' }));
			await settle();
		});

		it("Then a toast says it couldn't refresh, with the reason, instead of up to date", () => {
			expect(toasts.items.map((t) => [t.tone, t.text])).toEqual([
				['error', "Couldn't refresh: the database is locked"]
			]);
		});

		it("Then the toolbar says the view isn't up to date, with the reason in its tooltip", () => {
			const status = document.querySelector('.live') as HTMLElement;
			expect([status.textContent?.replace(/\s+/g, ' ').trim(), status.title]).toEqual([
				'Not up to date',
				"Couldn't read the latest: the database is locked. Showing what was read before."
			]);
		});
	});
});

describe('Given the toolbar before any data has arrived', () => {
	it('Then it says the app is live', () => {
		render(RefreshControl);

		expect(screen.getByText('Live')).toBeTruthy();
	});
});
