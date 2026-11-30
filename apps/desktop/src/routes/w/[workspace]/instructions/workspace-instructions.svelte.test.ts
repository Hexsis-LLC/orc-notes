import { render, screen, within } from '@testing-library/svelte';
import { flushSync } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { clearMocks, mockBackend } from '$lib/api/testing';
import { settle, testWorkflows } from '$lib/testing/entries';
import Page from './+page.svelte';

vi.mock('$app/state', () => ({
	page: { params: { workspace: 'orc-notes' }, url: new URL('http://app/w/orc-notes/instructions') }
}));

const workflows = [
	{
		...testWorkflows[0],
		transitions: [
			{ from: 'todo', to: 'doing' },
			{ from: null, to: 'done' }
		]
	}
];

describe('Given a workspace with instruction i6 and the work workflow', () => {
	beforeEach(async () => {
		mockBackend({
			workspace_instructions: () => ({
				instructions: [
					{
						id: 'i6',
						layer: 'workspace',
						harness: null,
						cadence: 'start',
						text: 'Deliver through Cadre.',
						reference: 'orcnotes://orc-notes/instruction/i6'
					}
				],
				workflows
			})
		});
		render(Page);
		await settle();
		flushSync();
	});

	afterEach(() => clearMocks());

	it('Then i6 is listed with its text and cadence', () => {
		const row = screen.getByText('Deliver through Cadre.').closest('li')!;

		expect(within(row).getByText('Session start or resume')).toBeTruthy();
	});

	it('Then i6 offers a copy link', () => {
		expect(screen.getByRole('button', { name: 'Copy link to i6' })).toBeTruthy();
	});

	it("Then the reference lists the workflow's statuses in order", () => {
		const table = screen.getByRole('table');
		const statuses = within(table)
			.getAllByRole('row')
			.slice(1)
			.map((r) => (r as HTMLTableRowElement).cells[0].textContent?.trim());

		expect(statuses).toEqual(['todo', 'doing', 'needs-human', 'done']);
	});

	it('Then a status shows its group and whether it needs you', () => {
		const row = within(screen.getByRole('table'))
			.getByText('needs-human')
			.closest('tr') as HTMLTableRowElement;

		expect([row.cells[1].textContent, row.cells[2].textContent]).toEqual(['Waiting', 'Yes']);
	});

	it('Then a transition from any status reads as any status', () => {
		expect(screen.getByText('Any status')).toBeTruthy();
	});
});
