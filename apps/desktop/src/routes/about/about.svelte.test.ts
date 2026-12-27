import { render, screen } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { flushSync } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { AppVersions, SkillStatus } from '$lib/api';
import { clearMocks, mockBackend, type Backend } from '$lib/api/testing';
import { emit } from '@tauri-apps/api/event';
import { settle } from '$lib/testing/entries';
import { toasts } from '$lib/nav/toasts.svelte';
import { testPage } from '$lib/testing/page.svelte';
import { setPlatform } from '$lib/platform';
import Page from './+page.svelte';

vi.mock('@tauri-apps/plugin-opener', () => ({ openUrl: vi.fn(() => Promise.resolve()) }));

// The page's history state, reactive as SvelteKit's: the menu's About Orc
// Notes names the About section, and `orcnotes://app/update` the Updates
// section with an update asked for. replaceState sets it as SvelteKit does.
vi.mock('$app/state', async () => ({
	page: (await import('$lib/testing/page.svelte')).testPage
}));
vi.mock('$app/navigation', async () => {
	const { testPage } = await import('$lib/testing/page.svelte');
	return {
		replaceState: vi.fn((_url: string, state: Record<string, unknown>) => {
			testPage.state = state;
		})
	};
});
const address = testPage;

const checksOffReason =
	'Update checks are off. Turn on Check for updates automatically, or run `orcnotes update checks on`.';

type Availability =
	{ state: 'unknown' } | { state: 'up_to_date' } | { state: 'newer'; version: string };

type Install =
	| { state: 'idle' }
	| { state: 'installing'; downloaded: number; total: number | null }
	| { state: 'installed'; version: string }
	| { state: 'downloaded'; version: string };

const updateStatus = (
	checkForUpdates = true,
	availability: Availability = { state: 'newer', version: '0.3.1' },
	install: Install = { state: 'idle' },
	checking = false
) => ({
	enabled: true,
	delivery: 'app_updater' as const,
	package_update_commands: [] as string[],
	reason: checkForUpdates ? null : checksOffReason,
	settings: {
		check_for_updates: checkForUpdates,
		last_checked_at: null,
		last_attempted_at: null,
		latest_release: availability.state === 'newer' ? availability.version : null,
		acknowledged_releases: []
	},
	settings_path: '/data/settings.json',
	availability,
	repository: 'Hexsis-LLC/orc-notes',
	install,
	checking
});

const skill = (installed: boolean, version: string | null): SkillStatus => ({
	folder: 'claude-code',
	harnesses: ['claude-code'],
	path: '/tmp/claude/skills/orcnotes/SKILL.md',
	installed,
	version,
	content: installed ? 'abcdef0123456789' : null,
	copy: !installed ? 'missing' : version === '0.2.0' ? 'current' : 'outdated'
});

/** The copy that Codex, Antigravity, and Grok Build share. */
const shared = (installed: boolean, version: string | null): SkillStatus => ({
	...skill(installed, version),
	folder: 'shared',
	harnesses: ['codex', 'antigravity', 'grok-build'],
	path: '/home/sam/.agents/skills/orcnotes/SKILL.md'
});

function backend(
	cli: { found: boolean; version: string | null; path: string | null; on_path?: boolean },
	status: SkillStatus,
	extra: Parameters<typeof mockBackend>[0] = {}
) {
	// The app keeps the install's state, as the core does (review M5).
	let install: Install = { state: 'idle' };
	return mockBackend({
		app_versions: () => ({
			app: { version: '0.2.0' },
			cli,
			skills: [status],
			skill: { version: '0.2.0', content: 'abcdef0123456789', acknowledged: false },
			other_copies: [
				{
					workspace: 'skills',
					path: '/dev/skills/.claude/skills/orcnotes/SKILL.md',
					readers: ['claude-code', 'grok-build'],
					copy: 'outdated',
					version: '0.1.0'
				}
			],
			about: {
				license: 'MIT',
				repository: 'https://github.com/Hexsis-LLC/orc-notes',
				data_dir: '/data'
			},
			mismatch: false
		}),
		close_behaviour: () => ({ on_close: 'ask', can_keep_running: true }),
		update_status: () => updateStatus(true, undefined, install),
		set_update_check: (args) => updateStatus(Boolean(args.enabled)),
		check_for_updates: () => ({
			check: { outcome: 'checked', availability: { state: 'newer', version: '0.3.1' } },
			status: updateStatus()
		}),
		install_update: () => {
			install = { state: 'installed', version: '0.3.1' };
			return { installed: '0.3.1' };
		},
		restart_app: () => null,
		reveal_data_folder: () => null,
		skill_install: () => skill(true, '0.2.0'),
		skill_update: () => skill(true, '0.2.0'),
		skill_remove: () => skill(false, null),
		sync_status: () => ({
			connected: false,
			connection: null,
			last_disconnect: null,
			stream: { state: 'off' },
			machines: [],
			service_version: null,
			skew_seconds: null,
			stopped: [],
			to_share: [],
			to_share_machine: { instructions: [], friction_policies: [] },
			to_renumber: [],
			renumbered: []
		}),
		...extra
	});
}

/** Settings over these versions, on an app and, unless given, a CLI at 0.2.0. */
function showing(versions: Partial<AppVersions>) {
	return backend(found, skill(true, '0.2.0'), {
		app_versions: () => ({
			app: { version: '0.2.0' },
			cli: found,
			skills: [skill(true, '0.2.0'), shared(true, '0.2.0')],
			skill: { version: '0.2.0', content: 'abcdef0123456789', acknowledged: true },
			other_copies: [],
			mismatch: false,
			...versions
		})
	});
}

async function show() {
	render(Page);
	await settle();
	flushSync();
}

const found = { found: true, version: '0.2.0', path: '/usr/local/bin/orcnotes' };

describe('Given an older skill and a CLI that reports a version', () => {
	let calls: Backend;

	beforeEach(async () => {
		calls = backend(found, skill(true, '0.1.0'));
		await show();
	});

	afterEach(() => clearMocks());

	it("Then the screen shows the CLI's version and path", () => {
		expect(screen.getByText('/usr/local/bin/orcnotes')).toBeTruthy();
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
			expect((await screen.findByText(/skills ack/)).textContent).toMatch(
				/reread the skill and run orcnotes skills ack before their next write/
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

	afterEach(() => {
		clearMocks();
		toasts.clear();
	});

	it('When install is pressed, then the app installs it', () => {
		expect(calls.calls.map((c) => c.command)).toContain('skill_install');
	});

	it('When install is pressed, then a toast says it', () => {
		expect(toasts.items.map((t) => t.text)).toEqual(['Installed the Claude Code skill to 0.2.0']);
	});
});

describe("Given a skill file Orc Notes didn't write", () => {
	beforeEach(async () => {
		backend(found, { ...skill(true, null), content: null, copy: 'foreign' });
		await show();
	});

	afterEach(() => clearMocks());

	it("Then the screen says Orc Notes didn't install it and won't change it", () => {
		expect(screen.getByText(/Orc Notes didn't install this file and won't change it/)).toBeTruthy();
	});

	it('Then no action on the skill is offered', () => {
		expect(skillActions()).toEqual([]);
	});
});

describe('Given both copies up to date', () => {
	let calls: Backend;

	const both = () => ({
		app: { version: '0.2.0' },
		cli: found,
		skills: [skill(true, '0.2.0'), shared(true, '0.2.0')],
		skill: { version: '0.2.0', content: 'abcdef0123456789', acknowledged: true },
		other_copies: [],
		mismatch: false
	});

	beforeEach(async () => {
		calls = backend(found, skill(true, '0.2.0'), {
			app_versions: both,
			skill_remove: () => shared(false, null)
		});
		await show();
	});

	afterEach(() => {
		clearMocks();
		toasts.clear();
	});

	it("Then each copy's row is named for the agents it serves", () => {
		expect([
			screen.queryByText('Claude Code skill') !== null,
			screen.queryByText('Codex, Antigravity, and Grok Build skill') !== null
		]).toEqual([true, true]);
	});

	it('Then both rows say the copy is up to date', () => {
		expect(screen.getAllByText(/^up to date/)).toHaveLength(2);
	});

	it('Then no copy elsewhere is out of date', () => {
		expect(screen.queryByText('None out of date')).not.toBeNull();
	});

	it("Then the screen says linked worktrees aren't looked at", () => {
		expect(screen.queryByText(/main checkout, but not in linked worktrees/)).not.toBeNull();
	});

	describe("When the shared copy's removal is asked for", () => {
		beforeEach(() => userEvent.click(removeOf('Codex, Antigravity, and Grok Build skill')));

		it('Then the question names the three agents', () => {
			expect(
				screen.queryByRole('dialog', {
					name: 'Remove the Codex, Antigravity, and Grok Build skill?'
				})
			).not.toBeNull();
		});

		it('Then it says whose writes the CLI refuses', () => {
			expect(screen.getByRole('dialog').textContent?.replace(/\s+/g, ' ')).toContain(
				'refuses writes by agents in Codex, Antigravity, and Grok Build'
			);
		});

		it('Then nothing is removed yet', () => {
			expect(calls.calls.map((c) => c.command)).not.toContain('skill_remove');
		});
	});

	describe("When the shared copy's removal is confirmed", () => {
		beforeEach(async () => {
			await userEvent.click(removeOf('Codex, Antigravity, and Grok Build skill'));
			await userEvent.click(screen.getByRole('button', { name: 'Remove' }));
		});

		it('Then the app removes the shared copy alone', () => {
			expect(calls.calls.filter((c) => c.command === 'skill_remove').map((c) => c.args)).toEqual([
				{ folder: 'shared' }
			]);
		});
	});

	describe("When Claude Code's copy's removal is asked for", () => {
		beforeEach(() => userEvent.click(removeOf('Claude Code skill')));

		it("Then it says only Claude Code's agents' writes are refused", () => {
			expect(screen.getByRole('dialog').textContent?.replace(/\s+/g, ' ')).toContain(
				'refuses writes by agents in Claude Code,'
			);
		});
	});
});

describe.each([
	{ only: "Claude Code's copy", skills: [skill(true, '0.2.0'), shared(false, null)] },
	{ only: 'the shared copy', skills: [skill(false, null), shared(true, '0.2.0')] }
])('Given $only and no other', ({ skills }) => {
	beforeEach(async () => {
		showing({ skills });
		await show();
	});

	afterEach(() => clearMocks());

	it("When its removal is asked for, then the question says every agent's writes are refused", async () => {
		await userEvent.click(screen.getByRole('button', { name: 'Remove…' }));

		expect(screen.getByRole('dialog').textContent?.replace(/\s+/g, ' ')).toContain(
			"refuses every agent's writes"
		);
	});
});

describe('Given a copy newer than the app', () => {
	const newer = { ...skill(true, '0.3.0'), copy: 'newer' as const };

	afterEach(() => clearMocks());

	describe("When the CLI is the app's version", () => {
		beforeEach(async () => {
			showing({ skills: [newer, shared(true, '0.2.0')] });
			await show();
		});

		it('Then its row says to update Orc Notes or remove the copy', () => {
			expect(screen.queryByText(/Update Orc Notes, or remove this copy\./)).not.toBeNull();
		});

		it("Then its row says the CLI refuses agents' writes until then", () => {
			expect(screen.queryByText(/Until then, the CLI refuses agents' writes/)).not.toBeNull();
		});
	});

	it("When the CLI is as new as the copy, then nothing says it refuses agents' writes", async () => {
		showing({
			skills: [newer, shared(true, '0.2.0')],
			cli: { found: true, version: '0.3.0', path: '/usr/local/bin/orcnotes', matches: false }
		});
		await show();

		expect(screen.queryByText(/refuses agents' writes/)).toBeNull();
	});
});

describe('Given both copies out of date and a skill an agent has yet to acknowledge', () => {
	beforeEach(async () => {
		backend(found, skill(true, '0.1.0'), {
			app_versions: () => ({
				app: { version: '0.2.0' },
				cli: found,
				skills: [skill(true, '0.1.0'), shared(true, '0.1.0')],
				skill: { version: '0.2.0', content: 'abcdef0123456789', acknowledged: false },
				other_copies: [],
				mismatch: true
			}),
			skill_update: () => shared(true, '0.2.0')
		});
		await show();
	});

	afterEach(() => {
		clearMocks();
		toasts.clear();
	});

	it('When the shared copy is updated, then only its row says what agents do next', async () => {
		await userEvent.click(
			screen.getByRole('button', {
				name: 'Update to 0.2.0',
				description: 'Codex, Antigravity, and Grok Build skill'
			})
		);

		expect(await screen.findAllByText(/skills ack/)).toHaveLength(1);
	});
});

describe('Given an acknowledged skill and no copy for Claude Code', () => {
	beforeEach(async () => {
		backend(found, skill(false, null), {
			app_versions: () => ({
				app: { version: '0.2.0' },
				cli: found,
				skills: [skill(false, null), shared(true, '0.2.0')],
				skill: { version: '0.2.0', content: 'abcdef0123456789', acknowledged: true },
				other_copies: [],
				mismatch: false
			})
		});
		await show();
	});

	afterEach(() => {
		clearMocks();
		toasts.clear();
	});

	it('When it is installed, then nothing says agents must acknowledge it', async () => {
		await userEvent.click(screen.getByRole('button', { name: 'Install' }));
		await settle();

		expect(screen.queryByText(/skills ack/)).toBeNull();
	});
});

describe("Given a skill file that can't be read", () => {
	beforeEach(async () => {
		backend(found, { ...skill(true, null), content: null, copy: 'unreadable' });
		await show();
	});

	afterEach(() => clearMocks());

	it("Then the screen says it can't be read", () => {
		expect(screen.queryByText("Can't be read")).not.toBeNull();
	});

	it('Then no action on the skill is offered', () => {
		expect(skillActions()).toEqual([]);
	});
});

describe("Given an older copy in one of Codex's own folders", () => {
	beforeEach(async () => {
		backend(found, skill(true, '0.2.0'), {
			app_versions: () => ({
				app: { version: '0.2.0' },
				cli: found,
				skills: [skill(true, '0.2.0')],
				other_copies: [
					{
						workspace: null,
						path: '/home/sam/.codex/skills/orcnotes/SKILL.md',
						readers: ['codex', 'grok-build'],
						copy: 'outdated',
						version: '0.1.0'
					}
				],
				mismatch: false
			})
		});
		await show();
	});

	afterEach(() => clearMocks());

	it('Then it is listed with its path', () => {
		expect(screen.queryByText('/home/sam/.codex/skills/orcnotes/SKILL.md')).not.toBeNull();
	});

	it('Then the agents that load it are named', () => {
		expect(screen.queryByText('Codex and Grok Build')).not.toBeNull();
	});

	it('Then the screen says the CLI refuses writes in every workspace', () => {
		expect(screen.queryByText(/refuses agents' writes in every workspace\./)).not.toBeNull();
	});
});

describe('Given stale copies in folders Orc Notes only reads', () => {
	const inWorkspace = {
		workspace: 'skills',
		path: '/dev/skills/.claude/skills/orcnotes/SKILL.md',
		readers: ['claude-code', 'grok-build'],
		copy: 'outdated' as const,
		version: '0.1.0'
	};
	const inHome = {
		...inWorkspace,
		workspace: null,
		path: '/home/sam/.codex/skills/orcnotes/SKILL.md'
	};

	afterEach(() => clearMocks());

	it('When each is in a workspace, then the screen says the CLI refuses writes there', async () => {
		showing({ other_copies: [inWorkspace] });
		await show();

		expect(screen.queryByText(/refuses agents' writes in its workspace\./)).not.toBeNull();
	});

	it('When only some are in a workspace, then the screen says where each holds writes', async () => {
		showing({ other_copies: [inHome, inWorkspace] });
		await show();

		expect(
			screen.queryByText(/in its workspace, or in every workspace when it isn't in one\./)
		).not.toBeNull();
	});

	it('When one is newer than the app, then the screen says updating Orc Notes helps too', async () => {
		showing({ other_copies: [{ ...inHome, copy: 'newer', version: '0.3.0' }] });
		await show();

		expect(screen.queryByText(/For a newer one, you can update Orc Notes instead/)).not.toBeNull();
	});

	it("When the CLI isn't the app's version, then nothing says it refuses agents' writes", async () => {
		showing({
			other_copies: [inHome],
			cli: { found: true, version: '0.1.0', path: '/usr/local/bin/orcnotes', matches: false }
		});
		await show();

		expect(screen.queryByText(/refuses agents' writes/)).toBeNull();
	});
});

describe('Given no CLI', () => {
	beforeEach(async () => {
		backend({ found: false, version: null, path: null }, skill(true, '0.2.0'));
		await show();
	});

	afterEach(() => clearMocks());

	it('Then the screen says no CLI was found', () => {
		expect(screen.getByText(/Not found on your login shell/)).toBeTruthy();
	});
});

describe('Given a copy an agent removed after Settings opened', () => {
	beforeEach(async () => {
		let reads = 0;
		backend(found, skill(true, '0.2.0'), {
			app_versions: () => ({
				app: { version: '0.2.0' },
				cli: found,
				skills: [reads++ === 0 ? skill(true, '0.2.0') : skill(false, null)],
				mismatch: false
			}),
			skill_remove: () => {
				throw { code: 'NO_CHANGE', message: "The skill isn't installed.", details: null };
			}
		});
		await show();
	});

	afterEach(() => {
		clearMocks();
		toasts.clear();
	});

	describe('When its removal is refused', () => {
		beforeEach(async () => {
			await userEvent.click(screen.getByRole('button', { name: 'Remove…' }));
			await userEvent.click(screen.getByRole('button', { name: 'Remove' }));
			await settle();
		});

		it("Then the row says it isn't installed", () => {
			expect(screen.queryByText('Not installed')).not.toBeNull();
		});

		it("Then the core's message still shows", () => {
			expect(screen.getByRole('alert').textContent).toContain("The skill isn't installed.");
		});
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

describe('Given update checks on and Orc Notes 0.3.1 out', () => {
	let calls: Backend;

	beforeEach(async () => {
		calls = backend(found, skill(true, '0.2.0'));
		await show();
	});

	afterEach(() => clearMocks());

	describe('When Settings opens', () => {
		it('Then the status says 0.3.1 is available', () => {
			expect(screen.queryByText('Orc Notes 0.3.1 is available.')).not.toBeNull();
		});

		it('Then Check now and Update app are enabled', () => {
			const buttons = ['Check now', 'Update app'].map(
				(name) => screen.getByRole('button', { name }) as HTMLButtonElement
			);

			expect(buttons.map((b) => b.disabled)).toEqual([false, false]);
		});

		it('Then the automatic check switch shows on, as the shared settings say', () => {
			const toggle = screen.getByRole('switch', { name: 'Check for updates automatically' });

			expect(toggle.getAttribute('aria-checked')).toBe('true');
		});

		it("Then the skill's content hash shows, and that no agent has acknowledged it", () => {
			expect([
				screen.queryByText('abcdef0123456789') !== null,
				screen.queryByText(/not yet acknowledged by an agent/) !== null
			]).toEqual([true, true]);
		});

		it('Then the out-of-date copy in a workspace is listed with its path', () => {
			expect(screen.getByText('/dev/skills/.claude/skills/orcnotes/SKILL.md')).toBeTruthy();
		});

		it('Then About names the MIT licence and the repository', () => {
			expect([
				screen.queryByText('MIT') !== null,
				screen.getByRole('link', { name: 'github.com/Hexsis-LLC/orc-notes' }).getAttribute('href')
			]).toEqual([true, 'https://github.com/Hexsis-LLC/orc-notes']);
		});
	});

	describe('When Update app is pressed', () => {
		beforeEach(async () => {
			await userEvent.click(screen.getByRole('button', { name: 'Update app' }));
			await settle();
			flushSync();
		});

		it('Then the app installs the update', () => {
			expect(calls.calls.map((c) => c.command)).toContain('install_update');
		});

		it("Then it asks the person to restart, and doesn't restart by itself", () => {
			expect([
				screen.queryByRole('button', { name: 'Restart Orc Notes' }) !== null,
				calls.calls.some((c) => c.command === 'restart_app')
			]).toEqual([true, false]);
		});

		describe('When Restart Orc Notes is pressed', () => {
			beforeEach(() => userEvent.click(screen.getByRole('button', { name: 'Restart Orc Notes' })));

			it('Then the app restarts', () => {
				expect(calls.calls.map((c) => c.command)).toContain('restart_app');
			});
		});
	});

	describe('When the automatic check is switched off', () => {
		beforeEach(() =>
			userEvent.click(screen.getByRole('switch', { name: 'Check for updates automatically' }))
		);

		it('Then a toast says update checks are off', async () => {
			await settle();
			expect(toasts.items.map((t) => t.text)).toContain('Update checks turned off');
		});

		it('Then the shared setting is written off', () => {
			expect(calls.calls.find((c) => c.command === 'set_update_check')?.args).toEqual({
				enabled: false
			});
		});
	});

	describe('When Reveal in Finder is pressed', () => {
		beforeEach(() => userEvent.click(screen.getByRole('button', { name: 'Reveal in Finder' })));

		it('Then the app shows the data folder', () => {
			expect(calls.calls.map((c) => c.command)).toContain('reveal_data_folder');
		});
	});
});

describe('Given update checks on and a check by hand that takes a while', () => {
	let answer: { resolve: (value: unknown) => void; reject: (reason: unknown) => void };

	beforeEach(async () => {
		backend(found, skill(true, '0.2.0'), {
			check_for_updates: () =>
				new Promise((resolve, reject) => {
					answer = { resolve, reject };
				})
		});
		await show();
		await userEvent.click(checkNow());
		await settle();
		flushSync();
	});

	afterEach(() => clearMocks());

	describe('When Check now is pressed and the check is still asking', () => {
		it('Then Check now is disabled', () => {
			expect(checkNow().disabled).toBe(true);
		});

		it('Then the live region says it is checking for updates', () => {
			const region = checkNow().closest('[class*="row"]')?.querySelector('[role="status"]');

			expect(region?.textContent?.trim()).toBe('Checking for updates…');
		});

		it('Then it shows the check working', () => {
			const button = checkNow();

			expect([button.getAttribute('aria-busy'), button.textContent?.trim()]).toEqual([
				'true',
				'Checking…'
			]);
		});
	});

	it('When the check finds a release, then Check now can be pressed again', async () => {
		answer.resolve({
			check: { outcome: 'checked', availability: { state: 'newer', version: '0.3.1' } },
			status: updateStatus()
		});
		await settle();
		flushSync();

		expect(checkNow().disabled).toBe(false);
	});

	it('When the check fails, then Check now can be pressed again', async () => {
		answer.reject({ code: 'IO', message: 'GitHub could not be reached' });
		await settle();
		flushSync();

		expect(checkNow().disabled).toBe(false);
	});
});

describe('Given the automatic check asking when Settings opens', () => {
	let calls: Backend;

	beforeEach(async () => {
		calls = backend(found, skill(true, '0.2.0'), {
			update_status: () => updateStatus(true, undefined, undefined, true)
		});
		await show();
	});

	afterEach(() => clearMocks());

	it('Then Check now shows the check working', () => {
		expect(checkNow().getAttribute('aria-busy')).toBe('true');
	});

	it('When Check now is pressed, then no second check starts', async () => {
		await userEvent.click(checkNow());
		await settle();

		expect(calls.calls.map((c) => c.command)).not.toContain('check_for_updates');
	});

	it('When the automatic check ends, then Check now can be pressed again', async () => {
		calls.set({ update_status: () => updateStatus() });
		await emit('update-check-finished', { error: null });
		await settle();
		flushSync();

		expect(checkNow().disabled).toBe(false);
	});
});

describe('Given About Orc Notes chosen from the app menu', () => {
	let scrolled: string[];

	beforeEach(async () => {
		address.state = { section: 'about' };
		scrolled = [];
		vi.spyOn(Element.prototype, 'scrollIntoView').mockImplementation(function (this: Element) {
			scrolled.push(this.id);
		});
		backend(found, skill(true, '0.2.0'));
		await show();
		await settle();
	});

	afterEach(() => {
		address.state = {};
		vi.restoreAllMocks();
		clearMocks();
	});

	it('When Settings opens, then it scrolls to its About section', () => {
		expect(scrolled.length).toBe(1);
	});
});

describe('Given data the move from OR Notes brought into the data folder', () => {
	const backup = '/data/com.exaby73.ornotes.backup-20261130';

	beforeEach(async () => {
		backend(found, skill(true, '0.2.0'), {
			data_move_record: () => ({
				from: '/data/com.exaby73.ornotes',
				to: '/data/com.hexsis.orcnotes',
				backup,
				moved_at: '2026-11-30T10:00:00Z',
				version: '0.3.0'
			})
		});
		await show();
	});

	afterEach(() => clearMocks());

	describe('When Settings shows About', () => {
		it('Then it says where the untouched original is kept', () => {
			expect(screen.getByText(backup)).toBeTruthy();
		});
	});
});

describe('Given update checks turned off', () => {
	beforeEach(async () => {
		backend(found, skill(true, '0.2.0'), { update_status: () => updateStatus(false) });
		await show();
	});

	afterEach(() => clearMocks());

	it('When Settings opens, then Check now and Update app are disabled, described by the reason', () => {
		const buttons = ['Check now', 'Update app'].map(
			(name) => screen.getByRole('button', { name }) as HTMLButtonElement
		);
		const described = buttons.map(
			(b) => document.getElementById(b.getAttribute('aria-describedby') ?? '')?.textContent
		);

		expect([buttons.map((b) => b.disabled), described]).toEqual([
			[true, true],
			[checksOffReason, checksOffReason]
		]);
	});
});

describe('Given Orc Notes up to date', () => {
	beforeEach(async () => {
		backend(found, skill(true, '0.2.0'), {
			update_status: () => updateStatus(true, { state: 'up_to_date' })
		});
		await show();
	});

	afterEach(() => clearMocks());

	it('When Settings opens, then Update app is disabled', () => {
		const button = screen.getByRole('button', { name: 'Update app' }) as HTMLButtonElement;

		expect(button.disabled).toBe(true);
	});
});

describe('Given Settings opened by orcnotes://app/update, as `orcnotes update` hands off', () => {
	let calls: Backend;

	beforeEach(async () => {
		address.state = { section: 'updates', update: true };
		vi.spyOn(Element.prototype, 'scrollIntoView').mockImplementation(() => {});
		calls = backend(found, skill(true, '0.2.0'));
		await show();
		await settle();
		flushSync();
	});

	afterEach(() => {
		address.state = {};
		vi.restoreAllMocks();
		clearMocks();
	});

	it('When Settings opens, then the app installs the update without a press', () => {
		expect(calls.calls.filter((c) => c.command === 'install_update').length).toBe(1);
	});

	it('When the install finishes, then it asks the person to restart', () => {
		expect(screen.queryByRole('button', { name: 'Restart Orc Notes' })).not.toBeNull();
	});
});

describe('Given Settings opened by orcnotes://app/update after a day, with nothing newer out', () => {
	let calls: Backend;

	beforeEach(async () => {
		address.state = { section: 'updates', update: true };
		vi.spyOn(Element.prototype, 'scrollIntoView').mockImplementation(() => {});
		toasts.clear();
		// The install's own check finds this version and records it once Settings
		// has read the old one, so only a reload after it shows the new check.
		let finish = () => {};
		let checkedAt = new Date(Date.now() - 86_400_000).toISOString();
		calls = backend(found, skill(true, '0.2.0'), {
			update_status: () => {
				const status = updateStatus(true, { state: 'up_to_date' });
				return { ...status, settings: { ...status.settings, last_checked_at: checkedAt } };
			},
			install_update: () =>
				new Promise((resolve) => {
					finish = () => {
						checkedAt = new Date().toISOString();
						resolve({ installed: null, downloaded: null });
					};
				})
		});
		await show();
		await settle();
		finish();
		await settle();
		flushSync();
	});

	afterEach(() => {
		address.state = {};
		toasts.clear();
		vi.restoreAllMocks();
		clearMocks();
	});

	it('Then the app looks for the newest release without a press', () => {
		expect(calls.calls.filter((c) => c.command === 'install_update').length).toBe(1);
	});

	it('Then the status says Orc Notes is up to date', () => {
		expect(screen.queryByText('Orc Notes is up to date.')).not.toBeNull();
	});

	it('Then Last checked shows the new check', () => {
		expect(screen.queryByText('just now')).not.toBeNull();
	});

	it('Then it offers no restart', () => {
		expect(screen.queryByRole('button', { name: 'Restart Orc Notes' })).toBeNull();
	});
});

describe('Given Settings opened again while an update downloads', () => {
	beforeEach(async () => {
		backend(found, skill(true, '0.2.0'), {
			update_status: () =>
				updateStatus(true, undefined, { state: 'installing', downloaded: 40, total: 100 })
		});
		await show();
	});

	afterEach(() => clearMocks());

	it('Then it shows the download so far', () => {
		expect(screen.queryByText('40%')).not.toBeNull();
	});

	// A screen reader hears each stage once, not every percent.
	it('Then the live region names the stage, not the percentage', () => {
		const stage = updateStage();

		expect([stage.includes('Downloading the update'), stage.includes('%')]).toEqual([true, false]);
	});

	it('Then Update app is disabled', () => {
		const button = screen.getByRole('button', { name: 'Update app' }) as HTMLButtonElement;

		expect(button.disabled).toBe(true);
	});
});

describe('Given an update started that has no bytes yet', () => {
	beforeEach(async () => {
		backend(found, skill(true, '0.2.0'), {
			update_status: () =>
				updateStatus(true, undefined, { state: 'installing', downloaded: 0, total: null })
		});
		await show();
	});

	afterEach(() => clearMocks());

	// It waits on GitHub, so it doesn't claim a download that hasn't begun.
	it('Then the live region says it is connecting', () => {
		expect(updateStage()).toContain('Connecting to GitHub');
	});
});

describe('Given Settings opened again after an update installed', () => {
	beforeEach(async () => {
		backend(found, skill(true, '0.2.0'), {
			update_status: () => updateStatus(true, undefined, { state: 'installed', version: '0.3.1' })
		});
		await show();
	});

	afterEach(() => clearMocks());

	it('Then it asks the person to restart', () => {
		expect(screen.queryByRole('button', { name: 'Restart Orc Notes' })).not.toBeNull();
	});
});

describe('Given an update downloading, 40 of 100 bytes', () => {
	beforeEach(async () => {
		backend(found, skill(true, '0.2.0'), {
			update_status: () =>
				updateStatus(true, undefined, { state: 'installing', downloaded: 40, total: 100 })
		});
		await show();
	});

	afterEach(() => clearMocks());

	it('Then a progress bar shows 40 of 100', () => {
		const bar = screen.getByRole('progressbar') as HTMLProgressElement;

		expect([bar.value, bar.max]).toEqual([40, 100]);
	});

	it('Then the progress is in the Updates group', () => {
		const group = screen.getByRole('heading', { name: 'Updates' }).closest('section');

		expect(group?.contains(screen.getByRole('progressbar'))).toBe(true);
	});
});

describe('Given an update downloaded and installing', () => {
	beforeEach(async () => {
		backend(found, skill(true, '0.2.0'), {
			update_status: () =>
				updateStatus(true, undefined, { state: 'installing', downloaded: 100, total: 100 })
		});
		await show();
	});

	afterEach(() => clearMocks());

	it('Then it says it is installing', () => {
		expect(screen.queryByText('Installing…')).not.toBeNull();
	});
});

describe("Given an update installed and the versions that can't be read", () => {
	beforeEach(async () => {
		backend(found, skill(true, '0.2.0'), {
			update_status: () => updateStatus(true, undefined, { state: 'installed', version: '0.3.1' }),
			app_versions: () => {
				throw { code: 'IO', message: 'no versions' };
			}
		});
		await show();
	});

	afterEach(() => clearMocks());

	it('Then it still asks the person to restart', () => {
		expect(screen.queryByRole('button', { name: 'Restart Orc Notes' })).not.toBeNull();
	});
});

describe('Given Settings already open when orcnotes://app/update arrives', () => {
	let calls: Backend;

	beforeEach(async () => {
		vi.spyOn(Element.prototype, 'scrollIntoView').mockImplementation(() => {});
		calls = backend(found, skill(true, '0.2.0'));
		await show();
		address.state = { section: 'updates', update: true };
		await settle();
		flushSync();
	});

	afterEach(() => {
		address.state = {};
		vi.restoreAllMocks();
		clearMocks();
	});

	it('Then the app installs the update', () => {
		expect(calls.calls.filter((c) => c.command === 'install_update').length).toBe(1);
	});

	// So going Back to this history entry doesn't install it again.
	it('Then the request is cleared from the history entry', () => {
		expect(address.state.update).not.toBe(true);
	});
});

describe('Given Settings reopened while another window installs an update', () => {
	let install: Install;

	beforeEach(async () => {
		install = { state: 'installing', downloaded: 100, total: 100 };
		backend(found, skill(true, '0.2.0'), {
			update_status: () => updateStatus(true, undefined, install)
		});
		await show();
	});

	afterEach(() => clearMocks());

	describe('When the install finishes', () => {
		beforeEach(async () => {
			install = { state: 'installed', version: '0.3.1' };
			await emit('update-finished', { installed: '0.3.1', error: null });
			await settle();
			flushSync();
		});

		it('Then it asks the person to restart', () => {
			expect(screen.queryByRole('button', { name: 'Restart Orc Notes' })).not.toBeNull();
		});
	});

	describe('When the install fails', () => {
		beforeEach(async () => {
			install = { state: 'idle' };
			await emit('update-finished', { installed: null, error: 'the download failed' });
			await settle();
			flushSync();
		});

		it('Then Update app is enabled again', () => {
			const button = screen.getByRole('button', { name: 'Update app' }) as HTMLButtonElement;

			expect(button.disabled).toBe(false);
		});

		// Not a "Downloading" that never moves: this window says why too.
		it('Then the live region says why it failed', () => {
			expect(updateStage()).toContain('the download failed');
		});
	});
});

describe("Given Settings showing another window's failed install", () => {
	let install: Install;
	let statusFails: boolean;

	beforeEach(async () => {
		install = { state: 'idle' };
		statusFails = false;
		backend(found, skill(true, '0.2.0'), {
			update_status: () => {
				if (statusFails) throw { code: 'IO', message: "couldn't read the status" };
				return updateStatus(true, undefined, install);
			}
		});
		await show();
		await emit('update-finished', { installed: null, error: 'the download failed' });
		await settle();
		flushSync();
	});

	afterEach(() => clearMocks());

	// The other window tries again: this one mustn't say it failed meanwhile.
	describe('When another install starts', () => {
		beforeEach(async () => {
			install = { state: 'installing', downloaded: 0, total: null };
			await emit('update-started', null);
			await settle();
			flushSync();
		});

		it('Then the live region no longer says it failed', () => {
			expect(updateStage()).not.toContain('failed');
		});

		it('Then the live region says it is connecting', () => {
			expect(updateStage()).toContain('Connecting to GitHub');
		});
	});

	// The status still reads idle, so only clearing the failure keeps this
	// window from saying the retry failed.
	it("When another install starts and the status can't be read, then the live region doesn't say it failed", async () => {
		statusFails = true;
		await emit('update-started', null);
		await settle();
		flushSync();

		expect(updateStage()).not.toContain('failed');
	});
});

describe('Given an update whose install fails', () => {
	beforeEach(async () => {
		toasts.clear();
		backend(found, skill(true, '0.2.0'), {
			install_update: () => {
				throw { code: 'IO', message: 'the download failed' };
			}
		});
		await show();
		await userEvent.click(screen.getByRole('button', { name: 'Update app' }));
		await settle();
		flushSync();
	});

	afterEach(() => clearMocks());

	it('Then the live region says the update failed', () => {
		expect(updateStage()).toContain('failed');
	});

	// Announced once: an alert or an error toast as well would say it again.
	it('Then nothing else announces the failure', () => {
		expect([
			screen.queryAllByRole('alert').map((alert) => alert.textContent),
			toasts.items.map((toast) => toast.text)
		]).toEqual([[], []]);
	});
});

/** The Update row's live region: the install's stage. */
function updateStage(): string {
	return document.getElementById('update-stage')?.textContent ?? '';
}

describe('Given Update app pressed, and the download done before the install ends', () => {
	let stages: string[];

	beforeEach(async () => {
		stages = [];
		backend(found, skill(true, '0.2.0'), {
			install_update: async () => {
				await emit('update-progress', { downloaded: 100, total: 100 });
				await settle();
				flushSync();
				await emit('update-finished', { installed: '0.3.1', error: null });
				await settle();
				flushSync();
				return { installed: '0.3.1' };
			}
		});
		await show();
		const region = document.getElementById('update-stage')!;
		new MutationObserver(() => stages.push(region.textContent ?? '')).observe(region, {
			childList: true,
			characterData: true,
			subtree: true
		});
		await userEvent.click(screen.getByRole('button', { name: 'Update app' }));
		await settle();
		flushSync();
	});

	afterEach(() => clearMocks());

	// The page that started the install never flashes back a stage.
	it('Then the stages run forward, never back to Downloading after Installing', () => {
		const installing = stages.indexOf('Installing…');

		expect([
			installing >= 0,
			stages.slice(installing).some((stage) => stage.startsWith('Downloading'))
		]).toEqual([true, false]);
	});
});

describe('Given an install that ends while Settings opens, before it listens', () => {
	beforeEach(async () => {
		// The first read sees the install under way; it ends straight after,
		// and its event goes to nobody.
		let reads = 0;
		backend(found, skill(true, '0.2.0'), {
			update_status: () =>
				updateStatus(
					true,
					undefined,
					reads++ === 0
						? { state: 'installing', downloaded: 100, total: 100 }
						: { state: 'installed', version: '0.3.1' }
				)
		});
		await show();
		await settle();
		flushSync();
	});

	afterEach(() => clearMocks());

	it('Then it reads the status again once it listens, and asks the person to restart', () => {
		expect(screen.queryByRole('button', { name: 'Restart Orc Notes' })).not.toBeNull();
	});
});

// On Linux the system package manager updates Orc Notes: Updates shows the
// commands that update the package with Copy, and nothing that checks or
// installs; the data folder shows in Files (release-arch-linux FR-007).
describe('Given Settings on Linux', () => {
	const commands = [
		'cd "$(mktemp -d)"',
		'git clone --depth 1 https://github.com/Hexsis-LLC/orc-notes.git',
		'cd orc-notes/packaging/aur/orc-notes-bin',
		'makepkg -si'
	];
	let calls: Backend;

	beforeEach(async () => {
		setPlatform('linux');
		calls = backend(found, skill(true, '0.2.0'), {
			update_status: () => ({
				...updateStatus(true),
				enabled: false,
				delivery: 'package_manager',
				package_update_commands: commands,
				reason:
					"Orc Notes updates with your system's package manager, so the app checks for nothing."
			})
		});
		await show();
	});

	afterEach(() => {
		setPlatform('macos');
		clearMocks();
	});

	it('Then it offers no update-check switch', () => {
		expect(screen.queryByRole('switch')).toBeNull();
	});

	it('Then it offers neither Check now nor Update app', () => {
		expect(
			[
				screen.queryByRole('button', { name: 'Check now' }),
				screen.queryByRole('button', { name: 'Update app' })
			].filter(Boolean)
		).toEqual([]);
	});

	it('Then it says Orc Notes updates with the system, at its version', () => {
		expect(screen.getByText(/Orc Notes 0\.2\.0 updates with your system/)).toBeTruthy();
	});

	it('Then its row is labelled System package, not Updates a second time', () => {
		expect([screen.getAllByText('Updates').length, screen.queryByText('System package')]).toEqual([
			1,
			expect.anything()
		]);
	});

	it('Then it shows each command that updates the package', () => {
		const shown = screen.getByLabelText('Commands that update Orc Notes').textContent ?? '';
		expect(commands.every((command) => shown.includes(command))).toBe(true);
	});

	describe('When Copy is pressed', () => {
		beforeEach(async () => {
			await userEvent.click(screen.getByRole('button', { name: 'Copy commands' }));
			await settle();
		});

		it('Then the commands go to the clipboard, one per line', () => {
			expect(calls.clipboard).toEqual([commands.join('\n')]);
		});

		it('Then a toast confirms it', () => {
			expect(toasts.items.map((toast) => toast.text)).toContain('Commands copied');
		});
	});

	it('Then the data folder shows in Files', () => {
		expect(screen.getByRole('button', { name: 'Show in Files' })).toBeTruthy();
	});
});

// On Windows closing the window quits, and Settings gives the steps for PATH
// when the installer's folder is missing there (windows-release FR-009, FR-011).
describe('Given Settings on Windows with the CLI only beside the app', () => {
	const folder = 'C:\\Users\\sam\\AppData\\Local\\Orc Notes';

	beforeEach(async () => {
		setPlatform('windows');
		backend(
			{ found: true, version: '0.2.0', path: `${folder}\\orcnotes.exe`, on_path: false },
			skill(true, '0.2.0')
		);
		await show();
	});

	afterEach(() => {
		setPlatform('macos');
		clearMocks();
	});

	it('Then it has no General group', () => {
		expect(screen.queryByRole('heading', { name: 'General' })).toBeNull();
	});

	it("Then the CLI's row names the folder to add to Path", () => {
		expect(screen.getByText(folder, { exact: true })).toBeTruthy();
	});

	it("Then the CLI's row says agents can't run it", () => {
		const row = screen.getByText('orcnotes CLI').parentElement!.textContent!.replace(/\s+/g, ' ');
		expect(row).toMatch(/isn't on your PATH, where .* agents can't run orcnotes/);
	});

	it("Then the CLI's row says to reopen the editor, then start the agent from a new terminal", () => {
		const row = screen.getByText('orcnotes CLI').parentElement!.textContent!.replace(/\s+/g, ' ');
		expect(row).toMatch(
			/Then close the program your agent's terminal runs in, such as your editor, open it again, and start your agent from a new terminal/
		);
	});

	it('Then the data folder shows in Explorer', () => {
		expect(screen.getByRole('button', { name: 'Show in Explorer' })).toBeTruthy();
	});
});

// Windows updates from Settings as macOS does, except that the download waits
// for the restart, which installs it (windows-updater FR-001, FR-002).
describe('Given Settings on Windows with Orc Notes 0.3.1 out', () => {
	let calls: ReturnType<typeof backend>;
	let install: Install;

	beforeEach(async () => {
		setPlatform('windows');
		install = { state: 'idle' };
		calls = backend(
			{ found: true, version: '0.2.0', path: 'C:\\tools\\orcnotes.exe', on_path: true },
			skill(true, '0.2.0'),
			{
				update_status: () => ({ ...updateStatus(true, undefined, install), delivery: 'installer' }),
				install_update: () => {
					install = { state: 'downloaded', version: '0.3.1' };
					return { installed: null, downloaded: '0.3.1' };
				},
				restart_app: () => {
					throw { code: 'IO', message: "couldn't start the installer", details: null };
				}
			}
		);
		await show();
	});

	afterEach(() => {
		setPlatform('macos');
		clearMocks();
	});

	it("Then the Updates group has macOS's controls", () => {
		expect([
			screen.queryByRole('switch', { name: 'Check for updates automatically' }) !== null,
			screen.queryByRole('button', { name: 'Check now' }) !== null,
			screen.queryByRole('button', { name: 'Update app' }) !== null
		]).toEqual([true, true, true]);
	});

	it('Then the status says 0.3.1 is available', () => {
		expect(screen.getByText(/0\.3\.1 is available/)).toBeTruthy();
	});

	describe('When Update app is pressed', () => {
		beforeEach(async () => {
			await userEvent.click(screen.getByRole('button', { name: 'Update app' }));
			await settle();
			flushSync();
		});

		it('Then the live region says 0.3.1 is downloaded and a restart installs it', () => {
			expect(document.getElementById('update-stage')!.textContent).toBe(
				'Orc Notes 0.3.1 is downloaded. Restart to install it.'
			);
		});

		it("Then it offers the restart, and doesn't restart by itself", () => {
			expect([
				screen.queryByRole('button', { name: 'Restart Orc Notes' }) !== null,
				calls.calls.some((c) => c.command === 'restart_app')
			]).toEqual([true, false]);
		});

		it("When the installer can't start, then a toast says why and the restart stays", async () => {
			await userEvent.click(screen.getByRole('button', { name: 'Restart Orc Notes' }));
			await settle();
			expect([
				toasts.items.at(-1)?.text,
				screen.queryByRole('button', { name: 'Restart Orc Notes' }) !== null
			]).toEqual(["Couldn't restart Orc Notes: couldn't start the installer", true]);
		});
	});
});

describe('Given Settings on Windows with the CLI on PATH', () => {
	beforeEach(async () => {
		setPlatform('windows');
		backend(
			{ found: true, version: '0.2.0', path: 'C:\\tools\\orcnotes.exe', on_path: true },
			skill(true, '0.2.0')
		);
		await show();
	});

	afterEach(() => {
		setPlatform('macos');
		clearMocks();
	});

	it("Then the CLI's row says nothing about adding a folder to Path", () => {
		expect(screen.queryByText(/Edit environment variables/)).toBeNull();
	});
});

describe('Given Settings on Windows with no CLI', () => {
	beforeEach(async () => {
		setPlatform('windows');
		backend({ found: false, version: null, path: null, on_path: false }, skill(true, '0.2.0'));
		await show();
	});

	afterEach(() => {
		setPlatform('macos');
		clearMocks();
	});

	it("Then the CLI's row says it's neither on PATH nor beside the app", () => {
		const row = screen.getByText('orcnotes CLI').parentElement!.textContent!.replace(/\s+/g, ' ');
		expect(row).toMatch(/Not found on your PATH or beside the app/);
	});
});

/** Settings' Check now, whatever it says while it works. */
function checkNow(): HTMLButtonElement {
	return screen.getByRole('button', { name: /^(Check now|Checking…)$/ }) as HTMLButtonElement;
}

/** The Remove… of the row with this label. */
function removeOf(row: string): HTMLElement {
	return screen.getByRole('button', { name: 'Remove…', description: row });
}

/** The names of the actions on the skill that the screen offers. */
function skillActions(): string[] {
	return screen
		.getAllByRole('button')
		.map((button) => button.textContent?.trim() ?? '')
		.filter((name) => /^(Install|Update to|Remove)/.test(name));
}
