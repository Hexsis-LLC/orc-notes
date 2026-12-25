import { fireEvent, render, screen } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import axe from 'axe-core';
import type { Component } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { installFixtures, requestClose, setFixturePlatform } from '$lib/api/fixtures/index';
import { setPlatform } from '$lib/platform';
import { clearMocks } from '$lib/api/testing';
import { settle } from '$lib/testing/entries';
import { views } from '$lib/testing/views';
import ViewHarness from './ViewHarness.svelte';

const state = vi.hoisted(() => ({
	route: '/',
	url: new URL('http://app/'),
	params: {} as Record<string, string>
}));
vi.mock('$app/state', () => ({
	page: {
		get params() {
			return state.params;
		},
		get url() {
			return state.url;
		},
		get route() {
			return { id: state.route };
		},
		state: {}
	}
}));
vi.mock('$app/navigation', () => ({
	goto: vi.fn(),
	afterNavigate: vi.fn(),
	onNavigate: vi.fn(),
	beforeNavigate: vi.fn()
}));

/** What a keyboard user must reach: links, buttons, fields, and anything focusable. */
const CONTROLS = [
	'a[href]',
	'button:not(:disabled)',
	'input:not(:disabled)',
	'select:not(:disabled)',
	'textarea:not(:disabled)',
	'summary',
	'[tabindex]:not([tabindex="-1"])'
].join(', ');

/** Controls Enter or Space work on natively. */
const NATIVE = 'a[href], button, input, select, textarea, summary';

function targets(results: axe.Result[]) {
	return results.map((r) => ({ rule: r.id, nodes: r.nodes.map((n) => n.target.join(' ')) }));
}

function describeElement(element: Element) {
	const name =
		element.getAttribute('aria-label') ?? element.textContent?.replace(/\s+/g, ' ').trim();
	return `${element.tagName.toLowerCase()}: ${name}`;
}

async function show(View: Component) {
	render(ViewHarness, { view: View, inWorkspace: state.route.startsWith('/w/') });
	await settle();
}

describe.each(views)('Given $name with the sample data', (view) => {
	let View: Component;

	beforeEach(async () => {
		installFixtures();
		state.route = view.route;
		state.url = new URL(`http://app${view.url}`);
		state.params = view.params;
		View = (await view.load()).default;
	});

	afterEach(() => clearMocks());

	describe('When axe-core checks the window', () => {
		let results: axe.AxeResults;

		beforeEach(async () => {
			await show(View);
			results = await axe.run(document.body, {
				// jsdom doesn't lay out or paint: contrast is checked by the token
				// test and by hand (NFR-006).
				rules: { 'color-contrast': { enabled: false } }
			});
		});

		it('Then it reports no violations', () => {
			expect(targets(results.violations)).toEqual([]);
		});

		it('Then no element carries an ARIA attribute its role prohibits', () => {
			// axe only asks for review when such an element also has text, but
			// assistive technology ignores the attribute either way.
			expect(targets(results.incomplete.filter((r) => r.id === 'aria-prohibited-attr'))).toEqual(
				[]
			);
		});
	});

	describe('When every button in it, and in any menu one opens, is pressed', () => {
		let commands: Set<string>;
		let names: string[];

		beforeEach(async () => {
			commands = new Set();
			installFixtures((command) => commands.add(command));
			await show(View);
			names = [];
			const pressed = new Set<Element>();
			// A menu's buttons appear once it opens, so look again after each press.
			// A view with more buttons than the cap fails rather than passing with
			// some left unpressed.
			for (let round = 0; ; round += 1) {
				const next = [...document.body.querySelectorAll('button:not(:disabled)')].find(
					(b) => !pressed.has(b)
				);
				if (!next) break;
				if (round === PRESS_CAP) {
					throw new Error(
						`${view.name} still has buttons to press after ${PRESS_CAP}; raise PRESS_CAP`
					);
				}
				pressed.add(next);
				// A toast's dismiss button closes the toast, not work.
				if (!next.closest('.toaster')) names.push(controlName(next));
				await fireEvent.click(next);
				await settle();
			}
		});

		it('Then no command it reaches changes a session, an entry, or a fog item', () => {
			expect([...commands].filter((c) => !ALLOWED_COMMANDS.has(c))).toEqual([]);
		});

		it('Then no button is named for changing work', () => {
			expect(
				names.filter(
					(name) =>
						CHANGES_WORK.test(name) &&
						!(view.name === 'Settings' && (SKILL_ACTIONS.test(name) || DELETE_WORKSPACE.test(name)))
				)
			).toEqual([]);
		});
	});

	describe('When Tab moves through the window', () => {
		let controls: Element[];
		let reached: Set<Element>;

		beforeEach(async () => {
			await show(View);
			// A closed dialog's buttons aren't on screen until it opens.
			// Tab stops once in a radio group, on its checked radio; arrow keys move within it.
			// A control the layout shows only at other widths, such as the View
			// menu of a narrow workspace header, isn't on screen either.
			controls = [...document.body.querySelectorAll(CONTROLS)].filter(
				(c) =>
					!c.closest('dialog:not([open])') &&
					!c.matches('input[type="radio"]:not(:checked)') &&
					!displayedNone(c)
			);
			reached = new Set();
			const user = userEvent.setup();
			for (let i = 0; i <= controls.length; i += 1) {
				await user.tab();
				if (document.activeElement) reached.add(document.activeElement);
			}
		});

		it('Then it reaches every control', () => {
			expect(controls.filter((c) => !reached.has(c)).map(describeElement)).toEqual([]);
		});

		it("Then every control but the map's canvas, a scrolling region, and the sidebar's width handle is native, so Enter or Space uses it", () => {
			// The canvas pans with the arrow keys and zooms with Cmd+= and Cmd+-,
			// which MapView's canvas tests cover; a region takes focus only to scroll;
			// the sidebar's handle resizes with the arrow keys, Home, End, and
			// Enter, which SidebarResizer's tests cover.
			expect(
				controls
					.filter(
						(c) =>
							!c.matches(
								`${NATIVE}, [aria-roledescription="canvas"], [role="region"], [role="separator"][aria-controls="sidebar"]`
							)
					)
					.map(describeElement)
			).toEqual([]);
		});
	});
});

/**
 * The commands a control may reach (AC-006): reading work, building and
 * resolving references, and the app's own settings, skill copy, data
 * folder, and sync connection. None changes a session, an entry, or a
 * fog item; `sync_connect` renumbers instructions once, as Settings › Sync
 * lists first (ADR 0007, decision "Let the app renumber instructions when
 * it connects").
 */
const ALLOWED_COMMANDS = new Set([
	'database_status',
	'workspaces',
	'waiting_on_you',
	'workspace',
	'entries',
	'map',
	'entry',
	'human_note',
	'history',
	'version',
	'compare',
	'activity',
	'session_log',
	'session_overview',
	'harnesses',
	'machine_instructions',
	'workspace_instructions',
	'build_reference',
	'resolve_reference',
	'setup_prompt',
	'app_versions',
	'skill_install',
	'skill_update',
	'skill_remove',
	'update_status',
	'set_update_check',
	'check_for_updates',
	'install_update',
	'restart_app',
	'reveal_data_folder',
	'data_move_record',
	'sync_status',
	'sync_connect',
	'sync_disconnect',
	'other_machines',
	'sync_now',
	// Settings › Workspaces reads what a delete would remove; the delete
	// itself waits for the name typed, which no press here does.
	'workspace_delete_preview',
	// Settings › General reads what closing the window does, the app's own
	// setting (close-to-menu-bar FR-011).
	'close_behaviour',
	'plugin:clipboard-manager|write_text',
	'plugin:opener|open_url',
	'plugin:deep-link|get_current',
	'plugin:event|listen',
	'plugin:event|unlisten'
]);

/** Names that would change work, as a control's first word. */
const CHANGES_WORK =
	/^(add|create|new|edit|rename|delete|move|set|mark|dismiss|resolve|restore|archive|close|reopen|assign|save|change|write|answer|approve|reject)\b/i;

/**
 * The one control that changes work: Settings › Workspaces' Delete…, named
 * "Delete <workspace>…" for each row, a person's delete, which opens a
 * dialog that needs the name typed (workspace-delete FR-018). Only Settings
 * may have it.
 */
const DELETE_WORKSPACE = /^Delete .+…$/;

/** Settings' controls for the app's own skill copy, which isn't work. */
const SKILL_ACTIONS = /^(Install|Update to .+|Remove…|Remove|Keep it)$/;

/** The most buttons one view's press loop presses before it fails. */
const PRESS_CAP = 50;

function controlName(element: Element): string {
	const text = (e: Element | null) => e?.textContent?.replace(/\s+/g, ' ').trim() ?? '';
	const labelledBy = element.getAttribute('aria-labelledby');
	if (labelledBy)
		return labelledBy
			.split(' ')
			.map((id) => text(document.getElementById(id)))
			.join(' ');
	return element.getAttribute('aria-label') ?? text(element);
}

async function axeViolations() {
	const results = await axe.run(document.body, { rules: { 'color-contrast': { enabled: false } } });
	return targets(results.violations);
}

function open(view: string) {
	const found = views.find((v) => v.name === view)!;
	installFixtures();
	state.route = found.route;
	state.url = new URL(`http://app${found.url}`);
	state.params = found.params;
	return found.load().then((m) => show(m.default));
}

describe('Given the list with the sample data', () => {
	afterEach(() => clearMocks());

	describe("When a card's waiting roll-up is opened", () => {
		beforeEach(async () => {
			await open('the list');
			await userEvent.click(screen.getAllByRole('button', { name: /waiting on you inside/ })[0]);
			if (!document.querySelector('.rollup .list')) throw new Error("The popover didn't open.");
		});

		it('Then axe-core reports no violations with the popover open', async () => {
			expect(await axeViolations()).toEqual([]);
		});
	});
});

// close-to-menu-bar AC-006: the close prompt shows over every view.
describe('Given the list with the sample data and the close behaviour set to ask', () => {
	afterEach(() => clearMocks());

	describe('When the window is closed', () => {
		beforeEach(async () => {
			await open('the list');
			await requestClose();
			await settle();
			if (!document.querySelector('dialog[open]')) throw new Error("The prompt didn't open.");
		});

		it('Then axe-core reports no violations with the prompt open', async () => {
			expect(await axeViolations()).toEqual([]);
		});
	});
});

describe('Given Settings with the sample data', () => {
	afterEach(() => clearMocks());

	describe("When a workspace's delete dialog is opened", () => {
		beforeEach(async () => {
			await open('Settings');
			await userEvent.click(screen.getAllByRole('button', { name: DELETE_WORKSPACE })[0]);
			if (!document.querySelector('dialog[open]')) throw new Error("The dialog didn't open.");
		});

		it('Then axe-core reports no violations with the dialog open', async () => {
			expect(await axeViolations()).toEqual([]);
		});
	});

	describe("When the skill's Remove dialog is opened", () => {
		beforeEach(async () => {
			await open('Settings');
			await userEvent.click(screen.getAllByRole('button', { name: /^Remove/ })[0]);
			if (!document.querySelector('dialog[open]')) throw new Error("The dialog didn't open.");
		});

		it('Then axe-core reports no violations with the dialog open', async () => {
			expect(await axeViolations()).toEqual([]);
		});
	});
});

// On Linux, Settings' Updates group shows the commands that update the
// package instead of the update controls (release-arch-linux FR-007), so it
// gets its own pass of the same checks.
describe('Given Settings with the sample data on Linux', () => {
	beforeEach(async () => {
		setFixturePlatform('linux');
		setPlatform('linux');
		await open('Settings');
	});

	afterEach(() => {
		setFixturePlatform('macos');
		setPlatform('macos');
		clearMocks();
	});

	describe('When axe-core checks the window', () => {
		let results: axe.AxeResults;

		beforeEach(async () => {
			results = await axe.run(document.body, { rules: { 'color-contrast': { enabled: false } } });
		});

		it('Then it reports no violations', () => {
			expect(targets(results.violations)).toEqual([]);
		});

		it('Then no element carries an ARIA attribute its role prohibits', () => {
			expect(targets(results.incomplete.filter((r) => r.id === 'aria-prohibited-attr'))).toEqual(
				[]
			);
		});

		it('Then the commands that update the package are shown', () => {
			expect(screen.getByText(/makepkg -si/)).toBeTruthy();
		});
	});
});

// On Windows, Settings has the Installer row and the CLI's Path steps
// (windows-release FR-010, FR-011), so it gets its own pass too.
describe('Given Settings with the sample data on Windows', () => {
	beforeEach(async () => {
		setFixturePlatform('windows');
		setPlatform('windows');
		await open('Settings');
	});

	afterEach(() => {
		setFixturePlatform('macos');
		setPlatform('macos');
		clearMocks();
	});

	it('When axe-core checks the window, then it reports no violations', async () => {
		const results = await axe.run(document.body, {
			rules: { 'color-contrast': { enabled: false } }
		});

		expect(targets(results.violations)).toEqual([]);
	});
});

// Another machine's views read its copy, and say so (sync-service AC-026).
describe.each(views.filter((view) => view.machine))('Given $name', (view) => {
	let reads: { command: string; args: Record<string, unknown> }[];

	beforeEach(async () => {
		reads = [];
		installFixtures((command, args) => reads.push({ command, args }));
		state.route = view.route;
		state.url = new URL(`http://app${view.url}`);
		state.params = view.params;
		await show((await view.load()).default);
	});

	afterEach(() => clearMocks());

	describe('When it shows', () => {
		it("Then every read of the workspace names the machine's copy", () => {
			const named = reads.filter(({ args }) => args.workspace === 'orc-notes');
			expect(
				named.filter(({ args }) => args.machine !== view.machine!.id).map((r) => r.command)
			).toEqual([]);
		});

		it('Then it reads the workspace at least once', () => {
			expect(reads.some(({ args }) => args.workspace === 'orc-notes')).toBe(true);
		});

		it('Then the read-only bar names the machine', () => {
			expect(
				screen.getByRole('note', { name: `${view.machine!.name}'s workspace, read-only` })
			).toBeTruthy();
		});
	});
});

/** Whether CSS takes `element` or one of its ancestors out of the layout. */
function displayedNone(element: Element): boolean {
	for (let at: Element | null = element; at; at = at.parentElement)
		if (getComputedStyle(at).display === 'none') return true;
	return false;
}
