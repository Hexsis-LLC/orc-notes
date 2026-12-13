import { render, screen, within } from '@testing-library/svelte';
import { flushSync } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { Instruction } from '$lib/api';
import { clearMocks, mockBackend } from '$lib/api/testing';
import { setHarnesses } from '$lib/format/harness.svelte';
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

// On a connected machine (sync-service FR-036): this machine's own, one it
// keeps to itself, one it keeps to Omarchy, and Omarchy's, kept here from its
// copy. Each row says which machines it applies on and whose it is.
describe("Given the MacBook Pro's instructions and Omarchy's kept here", () => {
	const mac = { id: 'id-mac', name: 'MacBook Pro' };
	const omarchy = { id: 'id-omarchy', name: 'Omarchy' };
	const scoped = (
		id: string,
		layer: Instruction['layer'],
		harness: string | null,
		machine: { id: string; name: string } | null,
		owner: { id: string; name: string }
	): Instruction => ({
		...instruction(id, layer, harness, 'start'),
		scope: { layer, harness, machine },
		owner
	});

	beforeEach(() => {
		mockBackend({
			machine_instructions: () => ({
				global: [
					scoped('i10', 'global', null, null, mac),
					scoped('i110', 'machine', null, mac, mac),
					scoped('i210', 'machine', null, omarchy, mac)
				],
				harness: [
					{
						harness: 't3-code',
						instructions: [scoped('i20', 'harness', 't3-code', null, omarchy)]
					}
				],
				this_machine: mac
			})
		});
	});

	afterEach(() => clearMocks());

	const rowOf = (id: string) => screen.getByText(`Instruction ${id}`).closest('li')!;

	describe('When the Instructions screen renders', () => {
		beforeEach(() => show());

		it("Then this machine's global instruction applies on every machine", () => {
			expect(rowOf('i10').textContent).toContain('Every machine');
		});

		it('Then the one kept to this machine says so', () => {
			expect(rowOf('i110').textContent).toContain('Only on this machine');
		});

		it('Then the one kept to Omarchy names Omarchy', () => {
			expect(rowOf('i210').textContent).toContain('Only on Omarchy');
		});

		it("Then Omarchy's instruction applies on every machine and names Omarchy as its owner", () => {
			expect(rowOf('i20').textContent).toContain('Every machine · from Omarchy');
		});

		it("Then this machine's own names no owner", () => {
			expect(rowOf('i10').textContent).not.toContain('from');
		});
	});

	// The reference Omarchy's Copy link gives opens here focused by machine
	// and ID (round 1 of #139, M2).
	describe("When the screen opens on Omarchy's i20 by machine and ID", () => {
		beforeEach(() => show('?focus=id-omarchy:i20'));

		it("Then Omarchy's i20 takes focus", () => {
			expect(document.activeElement).toBe(rowHolding('Instruction i20'));
		});
	});

	describe('When the screen opens on i20 by its ID alone', () => {
		beforeEach(() => show('?focus=i20'));

		it('Then i20 takes focus', () => {
			expect(document.activeElement).toBe(rowHolding('Instruction i20'));
		});
	});
});

describe('Given a global instruction on a machine that never connected', () => {
	beforeEach(() => {
		mockBackend({
			machine_instructions: () => ({
				global: [
					{
						...instruction('i1', 'global', null, 'start'),
						scope: { layer: 'global', harness: null, machine: null },
						owner: null
					}
				],
				harness: [],
				this_machine: null
			})
		});
	});

	afterEach(() => clearMocks());

	describe('When the Instructions screen renders', () => {
		beforeEach(() => show());

		it('Then its row says nothing of machines', () => {
			const row = screen.getByText('Instruction i1').closest('li')!;
			expect(row.textContent).not.toMatch(/machine/i);
		});
	});
});

/** This machine, connected as the MacBook Pro. */
const mbp = { id: 'm1', name: 'MacBook Pro' };
/** A machine the sync service no longer lists. */
const mac = { id: 'm9', name: 'mac' };

describe("Given this machine's global i110, and the global i90 kept from mac, which the sync service no longer lists", () => {
	beforeEach(() => {
		mockBackend({
			machine_instructions: () => ({
				global: [
					{
						...instruction('i110', 'global', null, 'start'),
						scope: { layer: 'global', harness: null, machine: null },
						owner: mbp
					},
					{
						...instruction('i90', 'global', null, 'start'),
						scope: { layer: 'global', harness: null, machine: null },
						owner: mac,
						not_applied: 'removed'
					}
				],
				harness: [],
				this_machine: mbp
			})
		});
	});

	afterEach(() => clearMocks());

	describe('When the Instructions screen renders', () => {
		beforeEach(() => show());

		it("Then i90's row says it's from mac, removed, and not applied", () => {
			expect(rowHolding('Instruction i90').textContent).toContain('from mac, removed; not applied');
		});

		it("Then i90 isn't listed under Global, where the applying ones are", () => {
			expect(within(section(/^Global/)).queryByText('Instruction i90')).toBeNull();
		});
	});
});

describe('Given an instruction for the registered harness Pi', () => {
	beforeEach(async () => {
		setHarnesses([{ id: 'pi', name: 'Pi', built_in: false, machine: null }]);
		mockBackend({
			machine_instructions: () => ({
				global: [],
				harness: [{ harness: 'pi', instructions: [instruction('i7', 'harness', 'pi', 'start')] }]
			})
		});
		await show();
	});

	afterEach(() => {
		clearMocks();
		setHarnesses([]);
	});

	it('When the Instructions screen renders, then its group is headed by its display name', () => {
		expect(within(section(/^Pi/)).getByText('Instruction i7')).toBeTruthy();
	});
});
