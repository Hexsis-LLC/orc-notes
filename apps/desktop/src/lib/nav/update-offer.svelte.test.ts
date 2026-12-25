import { emit } from '@tauri-apps/api/event';
import { flushSync } from 'svelte';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import type { Availability, Install, UpdateStatus } from '$lib/api';
import { clearMocks, mockBackend, type Backend } from '$lib/api/testing';
import { updateOffer } from './update-offer.svelte';

let offer: { readonly version: string | null };
let stop: () => void;

function start(): Promise<void> {
	stop = $effect.root(() => {
		offer = updateOffer();
	});
	return settle();
}

afterEach(() => {
	stop?.();
	clearMocks();
});

describe('Given the last check found 0.5.2, newer than this version', () => {
	beforeEach(async () => {
		mockBackend({ update_status: () => status({ state: 'newer', version: '0.5.2' }) });
		await start();
	});

	it('Then the sidebar offers 0.5.2', () => {
		expect(offer.version).toBe('0.5.2');
	});
});

describe('Given this version is the newest', () => {
	beforeEach(async () => {
		mockBackend({ update_status: () => status({ state: 'up_to_date' }) });
		await start();
	});

	it('Then the sidebar offers no update', () => {
		expect(offer.version).toBeNull();
	});
});

describe('Given update checks off and no check recorded', () => {
	beforeEach(async () => {
		mockBackend({
			update_status: () => ({
				...status({ state: 'unknown' }),
				reason: 'Update checks are off.'
			})
		});
		await start();
	});

	it('Then the sidebar offers no update', () => {
		expect(offer.version).toBeNull();
	});
});

describe('Given Linux, where the package manager updates the app and nothing checks', () => {
	beforeEach(async () => {
		mockBackend({
			update_status: () => ({
				...status({ state: 'unknown' }),
				enabled: false,
				delivery: 'package_manager',
				reason: "Orc Notes updates with your system's package manager."
			})
		});
		await start();
	});

	it('Then the sidebar offers no update', () => {
		expect(offer.version).toBeNull();
	});
});

describe('Given 0.5.2 installed and waiting for a restart', () => {
	beforeEach(async () => {
		mockBackend({
			update_status: () =>
				status({ state: 'newer', version: '0.5.2' }, { state: 'installed', version: '0.5.2' })
		});
		await start();
	});

	it('Then the sidebar offers no update', () => {
		expect(offer.version).toBeNull();
	});
});

// Windows checks and updates as macOS does (windows-updater FR-001, FR-002).
describe('Given Windows and the last check found 0.5.2', () => {
	it('When nothing is downloaded, then the sidebar offers 0.5.2', async () => {
		mockBackend({
			update_status: () => ({
				...status({ state: 'newer', version: '0.5.2' }),
				delivery: 'installer'
			})
		});
		await start();

		expect(offer.version).toBe('0.5.2');
	});

	it('When 0.5.2 is downloaded and waits for the restart, then the sidebar offers no update', async () => {
		mockBackend({
			update_status: () => ({
				...status({ state: 'newer', version: '0.5.2' }, { state: 'downloaded', version: '0.5.2' }),
				delivery: 'installer'
			})
		});
		await start();

		expect(offer.version).toBeNull();
	});
});

describe('Given this version the newest when the sidebar first read it', () => {
	let backend: Backend;

	beforeEach(async () => {
		backend = mockBackend({ update_status: () => status({ state: 'up_to_date' }) });
		await start();
	});

	it('When a check finds 0.5.2, then the sidebar offers it', async () => {
		backend.set({ update_status: () => status({ state: 'newer', version: '0.5.2' }) });
		await emit('update-check-finished', { error: null });
		await settle();

		expect(offer.version).toBe('0.5.2');
	});
});

describe('Given 0.5.2 offered', () => {
	let backend: Backend;

	beforeEach(async () => {
		backend = mockBackend({ update_status: () => status({ state: 'newer', version: '0.5.2' }) });
		await start();
	});

	it('When its install finishes, then the sidebar offers no update', async () => {
		backend.set({
			update_status: () =>
				status({ state: 'newer', version: '0.5.2' }, { state: 'installed', version: '0.5.2' })
		});
		await emit('update-finished', { installed: '0.5.2', error: null });
		await settle();

		expect(offer.version).toBeNull();
	});
});

describe('Given 0.5.2 offered while update checks are on', () => {
	let backend: Backend;

	beforeEach(async () => {
		backend = mockBackend({ update_status: () => status({ state: 'newer', version: '0.5.2' }) });
		await start();
	});

	it('When update checks are turned off, then the sidebar offers no update', async () => {
		backend.set({
			update_status: () => ({
				...status({ state: 'newer', version: '0.5.2' }),
				reason: 'Update checks are off.'
			})
		});
		await emit('update-settings-changed');
		await settle();

		expect(offer.version).toBeNull();
	});
});

describe('Given update checks off with 0.5.2 recorded', () => {
	let backend: Backend;

	beforeEach(async () => {
		backend = mockBackend({
			update_status: () => ({
				...status({ state: 'newer', version: '0.5.2' }),
				reason: 'Update checks are off.'
			})
		});
		await start();
	});

	it('When update checks are turned on, then the sidebar offers 0.5.2', async () => {
		backend.set({ update_status: () => status({ state: 'newer', version: '0.5.2' }) });
		await emit('update-settings-changed');
		await settle();

		expect(offer.version).toBe('0.5.2');
	});
});

/** The update status of a macOS build with update checks on. */
function status(availability: Availability, install: Install = { state: 'idle' }): UpdateStatus {
	return {
		enabled: true,
		delivery: 'app_updater',
		package_update_commands: [],
		reason: null,
		settings: {
			check_for_updates: true,
			last_checked_at: null,
			last_attempted_at: null,
			latest_release: availability.state === 'newer' ? availability.version : null,
			acknowledged_releases: []
		},
		settings_path: '/data/settings.json',
		availability,
		repository: 'Hexsis-LLC/orc-notes',
		install,
		checking: false
	};
}

async function settle(): Promise<void> {
	for (let i = 0; i < 5; i++) await new Promise((resolve) => setTimeout(resolve, 0));
	flushSync();
}
