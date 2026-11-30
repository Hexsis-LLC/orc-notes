import { render, screen } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { flushSync } from 'svelte';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { clearMocks, mockBackend, type Backend } from '$lib/api/testing';
import { announcements } from '$lib/nav/announce.svelte';
import { toasts } from '$lib/nav/toasts.svelte';
import CopyLink from './CopyLink.svelte';

async function settle(): Promise<void> {
	for (let i = 0; i < 5; i++) await new Promise((resolve) => setTimeout(resolve, 0));
	flushSync();
}

describe('Given a copy link for an entry', () => {
	let backend: Backend;

	beforeEach(async () => {
		backend = mockBackend({
			build_reference: () => ({ reference: 'orcnotes://orc-notes/entry/e12' })
		});
		render(CopyLink, {
			props: { target: { kind: 'entry', workspace: 'orc-notes', entry: 'e12' } }
		});
		await userEvent.click(screen.getByRole('button', { name: /copy link/i }));
		await settle();
	});

	afterEach(() => {
		clearMocks();
		toasts.clear();
	});

	it('Then the core builds the reference for that entry', () => {
		expect(backend.calls).toContainEqual({
			command: 'build_reference',
			args: { target: { kind: 'entry', workspace: 'orc-notes', entry: 'e12' } }
		});
	});

	it('Then the clipboard holds the reference', () => {
		expect(backend.clipboard).toEqual(['orcnotes://orc-notes/entry/e12']);
	});

	it('Then a toast says "Link copied", announced politely', () => {
		expect([toasts.items.map((t) => t.text), announcements.message]).toEqual([
			['Link copied'],
			'Link copied'
		]);
	});

	it('Then the button confirms the copy', () => {
		expect(screen.getByRole('button').textContent).toContain('Copied');
	});
});

describe('Given a copy link with nothing to copy', () => {
	beforeEach(() => {
		render(CopyLink, { props: { target: null } });
	});

	it('Then the button is disabled', () => {
		expect((screen.getByRole('button') as HTMLButtonElement).disabled).toBe(true);
	});
});
