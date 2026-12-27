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
	`prompt for ${o.harness}${o.harness_name ? ` named ${o.harness_name}` : ''}, repository ${o.repository ?? 'here'}, session ${o.session ?? 'default'}, rule ${o.repository_rule ? 'on' : 'off'}`;

const shown = () => screen.getByLabelText('Setup prompt').textContent;

let backend: Backend;

beforeEach(async () => {
	backend = mockBackend({
		setup_prompt: ({ options }) => {
			const o = options as SetupOptions;
			if (o.harness === 'Pi Agent') {
				throw {
					code: 'INVALID_NAME',
					message: "'Pi Agent' isn't a valid harness ID",
					details: { field: 'harness' }
				};
			}
			const builtIn = ['claude-code', 'codex', 'antigravity', 'grok-build', 't3-code'];
			if (!builtIn.includes(o.harness) && !o.harness_name) {
				throw {
					code: 'HARNESS_UNKNOWN',
					message: `'${o.harness}' isn't a harness Orc Notes builds in`,
					details: { field: 'harness_name' }
				};
			}
			if (o.harness_name === 'Claude Code') {
				throw {
					code: 'HARNESS_EXISTS',
					message: "Claude Code is the built-in harness claude-code's name",
					details: { field: 'harness_name' }
				};
			}
			if (o.session === 'bad\tname') {
				throw {
					code: 'INVALID_NAME',
					message: "'bad\tname' isn't a valid session name",
					details: { field: 'session' }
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

	describe('When Antigravity is chosen', () => {
		beforeEach(async () => {
			await userEvent.click(screen.getByText('Antigravity'));
			await settle();
		});

		it("Then it shows Antigravity's prompt", () => {
			expect(shown()).toBe('prompt for antigravity, repository here, session default, rule off');
		});
	});

	describe('When Grok Build is chosen', () => {
		beforeEach(async () => {
			await userEvent.click(screen.getByText('Grok Build'));
			await settle();
		});

		it("Then it shows Grok Build's prompt", () => {
			expect(shown()).toBe('prompt for grok-build, repository here, session default, rule off');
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

describe('Given the Add a project page with Other harness chosen', () => {
	const copyOff = () =>
		(screen.getByRole('button', { name: 'Copy prompt' }) as HTMLButtonElement).disabled;

	beforeEach(async () => {
		await userEvent.click(screen.getByText('Other harness'));
		await settle();
	});

	it('Then it asks for the harness ID and its display name', () => {
		expect([
			screen.getByRole('textbox', { name: 'Harness ID' }),
			screen.getByRole('textbox', { name: 'Display name' })
		]).toHaveLength(2);
	});

	it('Then Copy prompt is off until both are given', () => {
		expect(copyOff()).toBe(true);
	});

	it('Then the ID and the display name each take at most 64 characters', () => {
		expect([
			screen.getByRole('textbox', { name: 'Harness ID' }).getAttribute('maxlength'),
			screen.getByRole('textbox', { name: 'Display name' }).getAttribute('maxlength')
		]).toEqual(['64', '64']);
	});

	describe('When an ID and a display name are typed', () => {
		beforeEach(async () => {
			await userEvent.type(screen.getByRole('textbox', { name: 'Harness ID' }), 'pi-agent');
			await userEvent.type(screen.getByRole('textbox', { name: 'Display name' }), 'Pi Agent');
			await settle();
		});

		it("Then it shows the core's prompt for that harness, which registers it by that name", () => {
			expect(shown()).toBe(
				'prompt for pi-agent named Pi Agent, repository here, session default, rule off'
			);
		});

		it('Then Copy prompt is on', () => {
			expect(copyOff()).toBe(false);
		});
	});

	describe("When the core refuses the harness's ID", () => {
		beforeEach(async () => {
			await userEvent.type(screen.getByRole('textbox', { name: 'Harness ID' }), 'Pi Agent');
			await userEvent.type(screen.getByRole('textbox', { name: 'Display name' }), 'Pi Agent');
			await settle();
		});

		it('Then it says why and Copy prompt is off', () => {
			expect([screen.getByRole('alert').textContent, copyOff()]).toEqual([
				"'Pi Agent' isn't a valid harness ID",
				true
			]);
		});

		it('Then the ID field is marked invalid', () => {
			expect(screen.getByRole('textbox', { name: 'Harness ID' }).getAttribute('aria-invalid')).toBe(
				'true'
			);
		});
	});

	describe('When only an ID the core refuses is typed', () => {
		beforeEach(async () => {
			await userEvent.type(screen.getByRole('textbox', { name: 'Harness ID' }), 'Pi Agent');
			await settle();
		});

		it('Then it says why', () => {
			expect(screen.getByRole('alert').textContent).toBe("'Pi Agent' isn't a valid harness ID");
		});
	});

	describe('When only an ID the core accepts is typed', () => {
		beforeEach(async () => {
			await userEvent.type(screen.getByRole('textbox', { name: 'Harness ID' }), 'pi-agent');
			await settle();
		});

		it('Then it asks for the display name and shows no refusal', () => {
			expect([screen.queryByRole('alert'), screen.getByText(/Give the harness's ID/)]).toEqual([
				null,
				expect.anything()
			]);
		});
	});

	describe('When the core refuses the display name', () => {
		beforeEach(async () => {
			await userEvent.type(screen.getByRole('textbox', { name: 'Harness ID' }), 'claude');
			await userEvent.type(screen.getByRole('textbox', { name: 'Display name' }), 'Claude Code');
			await settle();
		});

		it('Then the display name field is marked invalid', () => {
			expect(
				screen.getByRole('textbox', { name: 'Display name' }).getAttribute('aria-invalid')
			).toBe('true');
		});

		it("Then the session field isn't marked invalid", () => {
			expect(screen.getByRole('textbox', { name: 'Session' }).hasAttribute('aria-invalid')).toBe(
				false
			);
		});
	});

	describe('When a built-in harness is chosen again', () => {
		beforeEach(async () => {
			await userEvent.type(screen.getByRole('textbox', { name: 'Harness ID' }), 'pi-agent');
			await userEvent.type(screen.getByRole('textbox', { name: 'Display name' }), 'Pi Agent');
			await userEvent.click(screen.getByText('Codex'));
			await settle();
		});

		it("Then it shows Codex's prompt, with no other harness to register", () => {
			expect(shown()).toBe('prompt for codex, repository here, session default, rule off');
		});
	});
});
