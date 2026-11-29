import { render, screen } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { flushSync } from 'svelte';
import { afterEach, beforeAll, beforeEach, describe, expect, it } from 'vitest';
import type { SkillStatus } from '$lib/api';
import { clearMocks, mockBackend, type Backend } from '$lib/api/testing';
import { settle } from '$lib/testing/entries';
import Page from './+page.svelte';

beforeAll(() => {
	// jsdom has no modal dialogs; these stand in for the browser's.
	HTMLDialogElement.prototype.showModal ??= function (this: HTMLDialogElement) {
		this.open = true;
	};
	HTMLDialogElement.prototype.close ??= function (this: HTMLDialogElement) {
		this.open = false;
	};
});

const skill = (installed: boolean, version: string | null): SkillStatus => ({
	harness: 'claude-code',
	path: '/tmp/claude/skills/ornotes/SKILL.md',
	installed,
	version
});

function backend(
	cli: { found: boolean; version: string | null; path: string | null },
	status: SkillStatus
) {
	return mockBackend({
		app_versions: () => ({ app: { version: '0.2.0' }, cli, skills: [status], mismatch: false }),
		skill_install: () => skill(true, '0.2.0'),
		skill_update: () => skill(true, '0.2.0'),
		skill_remove: () => skill(false, null)
	});
}

async function show() {
	render(Page);
	await settle();
	flushSync();
}

const found = { found: true, version: '0.2.0', path: '/usr/local/bin/ornotes' };

describe('Given an older skill and a CLI that reports a version', () => {
	let calls: Backend;

	beforeEach(async () => {
		calls = backend(found, skill(true, '0.1.0'));
		await show();
	});

	afterEach(() => clearMocks());

	it("Then the screen shows the CLI's version and path", () => {
		expect(screen.getByText('/usr/local/bin/ornotes')).toBeTruthy();
	});

	it("Then the screen shows the skill's path and version", () => {
		expect(screen.getByText('0.1.0')).toBeTruthy();
	});

	it('Then the screen points out that the versions differ', () => {
		expect(screen.getByRole('note').textContent).toContain('the Claude Code skill is 0.1.0');
	});

	describe('When the skill is updated', () => {
		beforeEach(() => userEvent.click(screen.getByRole('button', { name: 'Update to 0.2.0' })));

		it('Then the app updates it', () => {
			expect(calls.calls.map((c) => c.command)).toContain('skill_update');
		});

		it('Then the screen says agents acknowledge it before their next write', async () => {
			expect((await screen.findByText(/run/)).textContent).toMatch(
				/reread the skill and run ornotes skills ack before their next write/
			);
		});
	});

	describe('When removal is asked for but not confirmed', () => {
		beforeEach(async () => {
			await userEvent.click(screen.getByRole('button', { name: 'Remove…' }));
			await userEvent.click(screen.getByRole('button', { name: 'Keep it' }));
		});

		it('Then nothing is removed', () => {
			expect(calls.calls.map((c) => c.command)).not.toContain('skill_remove');
		});
	});

	describe('When removal is confirmed', () => {
		beforeEach(async () => {
			await userEvent.click(screen.getByRole('button', { name: 'Remove…' }));
			await userEvent.click(screen.getByRole('button', { name: 'Remove' }));
		});

		it('Then the app removes it', () => {
			expect(calls.calls.map((c) => c.command)).toContain('skill_remove');
		});
	});
});

describe('Given no installed skill', () => {
	let calls: Backend;

	beforeEach(async () => {
		calls = backend(found, skill(false, null));
		await show();
		await userEvent.click(screen.getByRole('button', { name: 'Install' }));
	});

	afterEach(() => clearMocks());

	it('When install is pressed, then the app installs it', () => {
		expect(calls.calls.map((c) => c.command)).toContain('skill_install');
	});
});

describe('Given no CLI', () => {
	beforeEach(async () => {
		backend({ found: false, version: null, path: null }, skill(true, '0.2.0'));
		await show();
	});

	afterEach(() => clearMocks());

	it('Then the screen says no CLI was found', () => {
		expect(screen.getByText(/CLI found/)).toBeTruthy();
	});
});

describe('Given a skill folder the core refuses to touch', () => {
	beforeEach(async () => {
		mockBackend({
			app_versions: () => ({
				app: { version: '0.2.0' },
				cli: found,
				skills: [skill(true, '0.2.0')],
				mismatch: false
			}),
			skill_remove: () => {
				throw {
					code: 'SKILL_SYMLINK',
					message: 'The skill folder is a symbolic link; remove it yourself.',
					details: null
				};
			}
		});
		await show();
		await userEvent.click(screen.getByRole('button', { name: 'Remove…' }));
		await userEvent.click(screen.getByRole('button', { name: 'Remove' }));
		await settle();
	});

	afterEach(() => clearMocks());

	it("When removal is refused, then the core's message shows", () => {
		expect(screen.getByRole('alert').textContent).toContain('symbolic link');
	});
});
