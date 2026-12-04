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

const omarchy: OtherMachine = {
	id: 'm2',
	name: 'omarchy',
	slot: 2,
	status: 'live',
	stopped: null,
	workspaces: [
		{
			workspace: {
				name: 'orc-notes',
				repo_root: null,
				created_at: '2026-12-03T10:00:00.000Z',
				last_activity_at: null
			},
			sessions: [
				{
					name: 'orchestrator',
					harness: 'claude-code',
					state: 'open',
					created_at: '2026-12-03T10:00:00.000Z',
					last_activity_at: null,
					closed_at: null,
					unfinished_count: 1,
					fog_count: 0
				}
			],
			entries: [
				{
					id: 'e12',
					title: 'Ship the parser',
					workflow: 'work',
					status: 'doing',
					status_group: 'in_progress',
					needs_human: false,
					session: 'orchestrator',
					parent: null,
					version: 1,
					updated_at: '2026-12-03T10:00:00.000Z',
					deleted: false,
					has_human_note: false
				}
			]
		}
	],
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
		mockBackend({ other_machines: () => ({ machines: [omarchy] }) });
		await show();
	});

	afterEach(() => clearMocks());

	it('Then it names the machine', () => {
		expect(screen.getByRole('heading', { level: 2, name: /omarchy/ })).toBeTruthy();
	});

	it('Then it lists the workspace', () => {
		expect(screen.getByRole('heading', { name: /orc-notes/ })).toBeTruthy();
	});

	it("Then it lists the machine's entry", () => {
		expect(screen.getByText('Ship the parser')).toBeTruthy();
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
				"Stopped at omarchy's operation 7: this version can't apply it yet. Updating Orc Notes usually fixes it."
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
						workspaces: [],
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

describe('Given a workspace with no sessions on another machine', () => {
	beforeEach(async () => {
		mockBackend({
			other_machines: () => ({
				machines: [{ ...omarchy, workspaces: [{ ...omarchy.workspaces[0], sessions: [] }] }]
			})
		});
		await show();
	});

	afterEach(() => clearMocks());

	it('Then it says the workspace has no sessions', () => {
		expect(screen.getByText('No sessions.')).toBeTruthy();
	});
});
