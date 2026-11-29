import { render, screen } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { flushSync } from 'svelte';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import type { SetupOptions } from '$lib/api';
import { clearMocks, mockBackend, type Backend } from '$lib/api/testing';
import { announcements } from '$lib/nav/announce.svelte';
import { toasts } from '$lib/nav/toasts.svelte';
import Page from './+page.svelte';

async function settle(): Promise<void> {
	for (let i = 0; i < 5; i++) await new Promise((resolve) => setTimeout(resolve, 0));
	flushSync();
}

/** The core's text stands in as the options it was asked for. */
const textFor = (o: SetupOptions) =>
	`prompt for ${o.harness}, repository ${o.repository ?? 'here'}, session ${o.session ?? 'default'}, rule ${o.repository_rule ? 'on' : 'off'}`;

const shown = () => screen.getByLabelText('Setup prompt').textContent;

let backend: Backend;

beforeEach(async () => {
	backend = mockBackend({
		setup_prompt: ({ options }) => {
			const o = options as SetupOptions;
			if (o.session === 'bad\tname') {
				throw {
					code: 'INVALID_NAME',
					message: "'bad\tname' isn't a valid session name",
					details: null
				};
			}
			return { prompt: textFor(o) };
		}
	});
	render(Page);
	await settle();
});

afterEach(() => {
	clearMocks();
	toasts.clear();
});

describe('Given the Add a project page', () => {
	describe('When it opens', () => {
		it("Then it shows the core's prompt for Claude Code, the agent's repository, the default session, and no rule", () => {
			expect(shown()).toBe('prompt for claude-code, repository here, session default, rule off');
		});
	});

	describe('When Codex is chosen', () => {
		beforeEach(async () => {
			// People click the segment's label; its radio is visually hidden.
			await userEvent.click(screen.getByText('Codex'));
			await settle();
		});

		it("Then it shows Codex's prompt", () => {
			expect(shown()).toBe('prompt for codex, repository here, session default, rule off');
		});
	});

	describe('When a repository path and a session name are typed', () => {
		beforeEach(async () => {
			await userEvent.type(screen.getByRole('textbox', { name: 'Repository' }), '~/dev/shop');
			await userEvent.type(screen.getByRole('textbox', { name: 'Session' }), 'lead');
			await settle();
		});

		it('Then the prompt names them', () => {
			expect(shown()).toBe('prompt for claude-code, repository ~/dev/shop, session lead, rule off');
		});
	});

	describe('When the repository rule is switched on', () => {
		beforeEach(async () => {
			await userEvent.click(screen.getByRole('switch', { name: 'Repository rule' }));
			await settle();
		});

		it('Then the prompt adds the rule', () => {
			expect(shown()).toBe('prompt for claude-code, repository here, session default, rule on');
		});
	});

	describe('When Copy prompt is pressed', () => {
		beforeEach(async () => {
			await userEvent.click(screen.getByRole('button', { name: 'Copy prompt' }));
			await settle();
		});

		it('Then the clipboard holds exactly the prompt shown', () => {
			expect(backend.clipboard).toEqual([
				'prompt for claude-code, repository here, session default, rule off'
			]);
		});

		it('Then a toast says "Prompt copied", announced politely', () => {
			expect([toasts.items.map((t) => t.text), announcements.message]).toEqual([
				['Prompt copied'],
				'Prompt copied'
			]);
		});
	});

	describe('When the core refuses the session name', () => {
		beforeEach(async () => {
			await userEvent.type(screen.getByRole('textbox', { name: 'Session' }), 'bad\tname', {
				skipClick: false
			});
			screen.getByRole('textbox', { name: 'Session' }).focus();
			await settle();
		});

		it('Then it says why and Copy prompt is off', () => {
			expect([
				screen.getByRole('alert').textContent,
				(screen.getByRole('button', { name: 'Copy prompt' }) as HTMLButtonElement).disabled
			]).toEqual(["'bad\tname' isn't a valid session name", true]);
		});
	});

	describe('When the harness is changed with the arrow keys', () => {
		beforeEach(async () => {
			screen.getByRole('radio', { name: 'Claude Code' }).focus();
			await userEvent.keyboard('{ArrowRight}');
			await settle();
		});

		it('Then Codex is chosen and its prompt shows', () => {
			expect([
				(screen.getByRole('radio', { name: 'Codex' }) as HTMLInputElement).checked,
				shown()
			]).toEqual([true, 'prompt for codex, repository here, session default, rule off']);
		});
	});

	describe('When Copy prompt is pressed with the keyboard', () => {
		beforeEach(async () => {
			screen.getByRole('button', { name: 'Copy prompt' }).focus();
			await userEvent.keyboard('{Enter}');
			await settle();
		});

		it('Then the prompt is copied', () => {
			expect(backend.clipboard).toHaveLength(1);
		});
	});
});
