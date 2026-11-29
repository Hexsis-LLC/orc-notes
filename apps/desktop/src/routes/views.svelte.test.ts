import { render, screen } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import axe from 'axe-core';
import type { Component } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { installFixtures } from '$lib/api/fixtures/index';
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

	describe('When Tab moves through the window', () => {
		let controls: Element[];
		let reached: Set<Element>;

		beforeEach(async () => {
			await show(View);
			// A closed dialog's buttons aren't on screen until it opens.
			controls = [...document.body.querySelectorAll(CONTROLS)].filter(
				(c) => !c.closest('dialog:not([open])')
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

		it("Then every control but the map's canvas is native, so Enter or Space uses it", () => {
			// The canvas pans with the arrow keys and zooms with Cmd+= and Cmd+-,
			// which MapView's canvas tests cover.
			expect(
				controls
					.filter((c) => !c.matches(`${NATIVE}, [aria-roledescription="canvas"]`))
					.map(describeElement)
			).toEqual([]);
		});
	});
});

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

describe('Given Settings with the sample data', () => {
	afterEach(() => clearMocks());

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
