import { cleanup, render } from '@testing-library/svelte';
import { flushSync } from 'svelte';
import { emit } from '@tauri-apps/api/event';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import type { Harness } from '$lib/api';
import { refreshAll } from '$lib/api';
import { clearMocks, emitDataChanged, mockBackend, type Backend } from '$lib/api/testing';
import FollowHarnesses from '$lib/testing/FollowHarnesses.svelte';
import { harnessName, setHarnesses } from './harness.svelte';

const claudeCode: Harness = {
	id: 'claude-code',
	name: 'Claude Code',
	built_in: true,
	machine: null
};
const pi: Harness = { id: 'pi', name: 'Pi', built_in: false, machine: null };

async function settle(): Promise<void> {
	for (let i = 0; i < 5; i++) await new Promise((resolve) => setTimeout(resolve, 0));
	flushSync();
}

describe('Given no harness list has been read', () => {
	beforeEach(() => setHarnesses([]));

	it('Then a built-in harness shows by its name', () => {
		expect(harnessName('t3-code')).toBe('T3 Code');
	});

	it('Then Antigravity and Grok Build show by their names', () => {
		expect([harnessName('antigravity'), harnessName('grok-build')]).toEqual([
			'Antigravity',
			'Grok Build'
		]);
	});

	it('Then a harness the list does not hold shows as its ID', () => {
		expect(harnessName('pi')).toBe('pi');
	});
});

describe('Given the harness list holds a registered harness', () => {
	beforeEach(() => setHarnesses([claudeCode, pi]));
	afterEach(() => setHarnesses([]));

	it('Then it shows by its display name', () => {
		expect(harnessName('pi')).toBe('Pi');
	});
});

describe('Given the app follows the harness list', () => {
	let backend: Backend;
	let list: Harness[];
	function reads(): number {
		return backend.calls.filter((call) => call.command === 'harnesses').length;
	}

	beforeEach(async () => {
		list = [claudeCode];
		backend = mockBackend({ harnesses: () => ({ harnesses: list }) });
		render(FollowHarnesses);
		await settle();
	});

	afterEach(async () => {
		cleanup();
		await settle();
		clearMocks();
		setHarnesses([]);
	});

	it('Then it reads the list once', () => {
		expect(reads()).toBe(1);
	});

	describe('When a harness is registered and the data changes', () => {
		beforeEach(async () => {
			list = [claudeCode, pi];
			await emitDataChanged();
			await settle();
		});

		it('Then the new harness shows by its display name', () => {
			expect(harnessName('pi')).toBe('Pi');
		});
	});

	describe('When a harness is registered and the person refreshes', () => {
		beforeEach(async () => {
			list = [claudeCode, pi];
			await refreshAll();
			await settle();
		});

		it('Then the new harness shows by its display name', () => {
			expect(harnessName('pi')).toBe('Pi');
		});
	});

	describe("When another machine's harness arrives through sync", () => {
		beforeEach(async () => {
			list = [claudeCode, pi];
			await emit('sync-changed');
			await settle();
		});

		it('Then the new harness shows by its display name', () => {
			expect(harnessName('pi')).toBe('Pi');
		});
	});
});
