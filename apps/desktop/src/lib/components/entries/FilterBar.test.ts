import { fireEvent, render, screen } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { testSessions, testWorkflows } from '$lib/testing/entries';
import FilterBar from './FilterBar.svelte';

const goto = vi.hoisted(() => vi.fn());
vi.mock('$app/navigation', () => ({ goto }));

const lastUrl = () => goto.mock.calls.at(-1)?.[0] as string;

function renderBar(filter = {}) {
	render(FilterBar, {
		filter,
		path: '/w/orc-notes/list',
		sessions: testSessions,
		workflows: testWorkflows
	});
}

describe('Given the filter bar with no filters', () => {
	beforeEach(() => {
		goto.mockReset();
		renderBar();
	});

	it('When a session is chosen, then the URL filters by that session', async () => {
		await fireEvent.change(screen.getByLabelText(/^Session/), { target: { value: 's1' } });

		expect(lastUrl()).toBe('/w/orc-notes/list?session=s1');
	});

	it('When Needs you is pressed, then the URL filters by needing the human', async () => {
		await userEvent.click(screen.getByRole('button', { name: 'Needs you' }));

		expect(lastUrl()).toBe('/w/orc-notes/list?needs-human=true');
	});

	it('When Show done is pressed, then the URL asks for all entries', async () => {
		await userEvent.click(screen.getByRole('button', { name: 'Show done' }));

		expect(lastUrl()).toBe('/w/orc-notes/list?all=true');
	});

	it('When text is typed, then the URL filters by that text once typing pauses', async () => {
		vi.useFakeTimers();
		await fireEvent.input(screen.getByRole('searchbox', { name: 'Filter by text' }), {
			target: { value: 'deploy' }
		});
		vi.advanceTimersByTime(250);
		vi.useRealTimers();

		expect(lastUrl()).toBe('/w/orc-notes/list?text=deploy');
	});
});

describe('Given filters for session s1, group waiting, and needing the human', () => {
	beforeEach(() => {
		goto.mockReset();
		renderBar({ session: 's1', group: 'waiting', needs_human: true });
	});

	it("When text is added, then the URL keeps ADR 0003's order", async () => {
		vi.useFakeTimers();
		await fireEvent.input(screen.getByRole('searchbox', { name: 'Filter by text' }), {
			target: { value: 'deploy' }
		});
		vi.advanceTimersByTime(250);
		vi.useRealTimers();

		expect(lastUrl()).toBe(
			'/w/orc-notes/list?session=s1&group=waiting&needs-human=true&text=deploy'
		);
	});
});

describe('Given a status filter in the work workflow', () => {
	beforeEach(() => {
		goto.mockReset();
		renderBar({ workflow: 'work', status: 'doing' });
	});

	it('When the workflow changes, then the status filter is dropped', async () => {
		await fireEvent.change(screen.getByLabelText(/^Workflow/), { target: { value: 'question' } });

		expect(lastUrl()).toBe('/w/orc-notes/list?workflow=question');
	});
});
