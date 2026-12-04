import { render, screen, within } from '@testing-library/svelte';
import { flushSync } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { Instruction } from '$lib/api';
import { clearMocks, mockBackend } from '$lib/api/testing';
import { settle } from '$lib/testing/entries';
import Page from './+page.svelte';

const state = vi.hoisted(() => ({ url: new URL('http://app/instructions') }));
vi.mock('$app/state', () => ({
	page: {
		get url() {
			return state.url;
		}
	}
}));

const instruction = (
	id: string,
	layer: Instruction['layer'],
	harness: string | null,
	cadence: string
): Instruction => ({
	id,
	layer,
	harness,
	cadence,
	text: `Instruction ${id}`,
	reference:
		harness || layer === 'global'
			? `orcnotes:///instruction/${id}`
			: `orcnotes://ws/instruction/${id}`
});

async function show(search = '') {
	state.url = new URL(`http://app/instructions${search}`);
	render(Page);
	await settle();
	flushSync();
}

/**
 * The list item holding `text`, found by its role: the row a focus test
 * expects to have focus, which the body never is (review rounds 2 and 3 of
 * #139).
 */
const rowHolding = (text: string) => {
	const rows = screen.getAllByRole('listitem').filter((row) => row.textContent?.includes(text));
	expect(rows).toHaveLength(1);
	return rows[0];
};

const section = (name: RegExp) =>
	screen.getByRole('heading', { level: 2, name }).closest('section')!;

describe('Given global instructions i1 and i2, a claude-code i3, and a codex i4', () => {
	beforeEach(() => {
		// The backend leaves out removed instructions, such as i5.
		mockBackend({
			machine_instructions: () => ({
				global: [
					instruction('i1', 'global', null, 'start'),
					instruction('i2', 'global', null, 'close')
				],
				harness: [
					{
						harness: 'claude-code',
						instructions: [instruction('i3', 'harness', 'claude-code', 'every:10')]
					},
					{ harness: 'codex', instructions: [instruction('i4', 'harness', 'codex', 'start')] }
				]
			})
		});
	});

	afterEach(() => clearMocks());

	describe('When the Instructions screen renders', () => {
		beforeEach(() => show());

		it('Then i1 and i2 are listed under Global', () => {
			const ids = within(section(/^Global/))
				.getAllByRole('listitem')
				.map((li) => li.textContent);

			expect(ids.map((t) => t?.match(/i\d/)?.[0])).toEqual(['i1', 'i2']);
		});

		it('Then i3 is listed under Claude Code', () => {
			expect(within(section(/^Claude Code/)).getByText('Instruction i3')).toBeTruthy();
		});

		it('Then i4 is listed under Codex', () => {
			expect(within(section(/^Codex/)).getByText('Instruction i4')).toBeTruthy();
		});

		it('Then an instruction shows its cadence', () => {
			const row = screen.getByText('Instruction i3').closest('li')!;

			expect(within(row).getByText('Every 10 writes')).toBeTruthy();
		});

		it('Then an instruction offers a copy link', () => {
			expect(screen.getByRole('button', { name: 'Copy link to i4' })).toBeTruthy();
		});

		it('Then nothing on the screen can change an instruction', () => {
			const labels = screen.getAllByRole('button').map((b) => b.getAttribute('aria-label'));

			expect(labels.every((label) => label?.startsWith('Copy link'))).toBe(true);
		});
	});

	describe("When the screen opens on i3's reference", () => {
		beforeEach(() => show('?focus=i3'));

		it('Then i3 takes focus', () => {
			expect(document.activeElement).toBe(rowHolding('Instruction i3'));
		});
	});
});

// Omarchy's global instruction has the same ID as this machine's; its
// reference opens here focused by machine and ID (sync-service FR-030).
describe("Given this machine's global i1 and Omarchy's global i1", () => {
	beforeEach(() => {
		mockBackend({
			machine_instructions: () => ({
				global: [instruction('i1', 'global', null, 'start')],
				harness: []
			}),
			other_machines: () => ({
				machines: [
					{
						id: 'id-omarchy',
						name: 'Omarchy',
						slot: 2,
						status: 'live',
						stopped: null,
						instructions: {
							global: [{ ...instruction('i1', 'global', null, 'start'), text: "Omarchy's i1" }],
							harness: []
						},
						friction_policies: []
					}
				]
			})
		});
	});

	afterEach(() => clearMocks());

	describe("When the screen opens on Omarchy's i1", () => {
		beforeEach(() => show('?focus=id-omarchy:i1'));

		it("Then Omarchy's i1 takes focus", () => {
			expect(document.activeElement).toBe(rowHolding("Omarchy's i1"));
		});
	});

	describe("When the screen opens on this machine's i1", () => {
		beforeEach(() => show('?focus=i1'));

		it("Then this machine's i1 takes focus", () => {
			expect(document.activeElement).toBe(rowHolding('Instruction i1'));
		});
	});
});

// Review round 2 of #139, L2: another machine's harness group shows the
// harness icon, as this machine's do.
describe("Given a claude-code instruction here and Omarchy's codex one", () => {
	beforeEach(() => {
		mockBackend({
			machine_instructions: () => ({
				global: [],
				harness: [
					{
						harness: 'claude-code',
						instructions: [instruction('i3', 'harness', 'claude-code', 'start')]
					}
				]
			}),
			other_machines: () => ({
				machines: [
					{
						id: 'id-omarchy',
						name: 'Omarchy',
						slot: 2,
						status: 'live',
						stopped: null,
						instructions: {
							global: [],
							harness: [
								{
									harness: 'codex',
									instructions: [instruction('i20', 'harness', 'codex', 'start')]
								}
							]
						},
						friction_policies: []
					}
				]
			})
		});
	});

	afterEach(() => clearMocks());

	describe('When the Instructions screen renders', () => {
		beforeEach(() => show());

		it("Then Omarchy's codex group has the harness icon", () => {
			const icon = (name: RegExp) =>
				screen.getByRole('heading', { level: 2, name }).querySelector('svg')!.innerHTML;

			expect(icon(/Codex on Omarchy/)).toBe(icon(/Claude Code/));
		});
	});
});
