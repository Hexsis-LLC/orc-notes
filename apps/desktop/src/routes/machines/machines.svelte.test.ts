import { render, screen } from '@testing-library/svelte';
import { flushSync } from 'svelte';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import type { OtherMachine } from '$lib/api';
import { clearMocks, mockBackend } from '$lib/api/testing';
import { settle } from '$lib/testing/entries';
import Page from './+page.svelte';

async function show() {
	render(Page);
	await settle();
	flushSync();
}

/** Omarchy's orc-notes, as the workspaces command gives its card. */
const omarchyCard = {
	name: 'orc-notes',
	repo_root: null,
	created_at: '2026-12-03T10:00:00.000Z',
	last_activity_at: null,
	open_sessions: 1,
	waiting_on_human: 0,
	reference: 'orcnotes://omarchy@orc-notes',
	location: null,
	machines: [],
	machine: { id: 'm2', name: 'omarchy' },
	read_only: true
};

const omarchy: OtherMachine = {
	id: 'm2',
	name: 'omarchy',
	slot: 2,
	status: 'live',
	stopped: null,
	instructions: {
		global: [
			{
				id: 'i20',
				layer: 'global',
				harness: null,
				cadence: 'start',
				text: 'Check the board.',
				reference: 'orcnotes:///instruction/i20'
			}
		],
		harness: [
			{
				harness: 'codex',
				instructions: [
					{
						id: 'i30',
						layer: 'harness',
						harness: 'codex',
						cadence: 'every:5',
						text: 'Reread the plan.',
						reference: 'orcnotes:///instruction/i30'
					}
				]
			}
		]
	},
	friction_policies: [{ kind: 'all', mode: 'fix', set_at: '2026-12-03T10:00:00.000Z' }]
};

describe('Given another machine whose copy holds a workspace', () => {
	beforeEach(async () => {
		mockBackend({
			other_machines: () => ({ machines: [omarchy] }),
			workspaces: () => ({ workspaces: [omarchyCard] })
		});
		await show();
	});

	afterEach(() => clearMocks());

	it('Then it names the machine', () => {
		expect(screen.getByRole('heading', { level: 2, name: /omarchy/ })).toBeTruthy();
	});

	it("Then its workspace opens Omarchy's copy in the main views", () => {
		expect(screen.getByRole('link', { name: 'orc-notes' }).getAttribute('href')).toBe(
			'/m/m2/w/orc-notes'
		);
	});

	it("Then it lists the machine's own instructions", () => {
		expect(screen.getByText('Check the board.')).toBeTruthy();
	});

	it('Then it labels the machine as a read-only copy', () => {
		const heading = screen.getByRole('heading', { level: 2, name: /omarchy/ });
		expect(heading.textContent).toContain('read-only copy');
	});

	it("Then it lists the machine's harness instructions, with their cadence", () => {
		const group = screen.getByRole('region', { name: 'Codex instructions on omarchy' });
		expect(group.textContent).toContain('Every 5 writes');
	});

	it("Then it lists the machine's friction policies, saying they apply only there", () => {
		const group = screen.getByRole('region', { name: 'Friction policies on omarchy' });
		expect(group.textContent).toMatch(/apply only on omarchy[\s\S]*Every kind[\s\S]*fix/);
	});

	it('Then it offers no action on the entry', () => {
		expect(screen.queryAllByRole('button')).toEqual([]);
	});
});

describe('Given a copy that stopped', () => {
	beforeEach(async () => {
		mockBackend({
			other_machines: () => ({
				machines: [{ ...omarchy, stopped: { machine: 'm2', seq: 7, why: 'its body is version 9' } }]
			})
		});
		await show();
	});

	afterEach(() => clearMocks());

	it('Then it says in one plain line where it stopped', () => {
		expect(
			screen.getByText(
				"omarchy's copy stopped at the service's operation 7: this copy couldn't apply it. The details say why."
			)
		).toBeTruthy();
	});

	it('Then the reason itself waits, collapsed, under Details', () => {
		const reason = screen.getByText('its body is version 9');
		expect((reason.closest('details') as HTMLDetailsElement).open).toBe(false);
	});
});

describe('Given no other machine', () => {
	beforeEach(async () => {
		mockBackend({ other_machines: () => ({ machines: [] }) });
		await show();
	});

	afterEach(() => clearMocks());

	it('Then it says so', () => {
		expect(screen.getByText(/No other machine's work here yet/)).toBeTruthy();
	});
});

describe("Given the other machines couldn't be read", () => {
	beforeEach(async () => {
		mockBackend({
			other_machines: () => {
				throw { code: 'STORAGE', message: 'The copy is locked.', details: null };
			}
		});
		await show();
	});

	afterEach(() => clearMocks());

	it('Then it says why', () => {
		expect(screen.getByText(/Couldn't read the other machines: The copy is locked./)).toBeTruthy();
	});
});

describe('Given another machine whose copy holds nothing yet', () => {
	beforeEach(async () => {
		mockBackend({
			other_machines: () => ({
				machines: [
					{
						...omarchy,
						instructions: { global: [], harness: [] },
						friction_policies: []
					}
				]
			})
		});
		await show();
	});

	afterEach(() => clearMocks());

	it('Then it says so', () => {
		expect(screen.getByText('Nothing from omarchy yet.')).toBeTruthy();
	});
});
