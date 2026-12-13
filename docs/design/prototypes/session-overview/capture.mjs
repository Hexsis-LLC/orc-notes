// Renders the Overview prototype inside the real app shell, headless, over the
// dev fixtures with every name scrubbed to neutral demo data, and writes one
// PNG per variant into screens/. Start the fixture front end first
// (`pnpm exec vite dev --port 24731 --strictPort --host 127.0.0.1` in
// apps/desktop), then run from the repository root:
//   BASE=http://127.0.0.1:24731 node docs/design/prototypes/session-overview/capture.mjs
// It loads Playwright from the desktop app's devDependencies. Nothing is opened
// on the desktop.
import { createRequire } from 'node:module';
import { mkdirSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { overviewHtml, overviewCss, icons } from './overview.mjs';

const here = dirname(fileURLToPath(import.meta.url));
const require = createRequire(join(here, '../../../../apps/desktop/package.json'));
const { chromium } = require('@playwright/test');
const BASE = process.env.BASE;
const OUT = join(here, 'screens');
mkdirSync(OUT, { recursive: true });

const scrub = [
	['~/dev/hexsis/internal/orc_notes', '~/src/acme-shop'],
	['~/dev/exaby73/skills', '~/src/storefront-api'],
	['~/dev/hexsis/site', '~/src/docs-site'],
	['~/code/orc-notes', '~/work/acme-shop'],
	['orc-notes', 'acme-shop'],
	['orchestrator', 'lead'],
	['hexsis-site', 'docs-site'],
	['security-pack', 'billing'],
	['reading-list', 'reading-list'],
	['poc-build', 'checkout-flow'],
	['Omarchy', 'Linux desktop'],
	['OR Notes', 'Acme']
];
const exact = [['skills', 'storefront-api']];

const own = {
	session: 'lead',
	state: 'open',
	lastActive: '4 min ago',
	harness: { name: 'T3 Code', id: 't3-code', since: '2 h ago' },
	history: [
		{ when: '2 h ago', exact: '12 Dec 2026, 09:52', from: 'Claude Code', to: 'T3 Code' },
		{ when: '2 days ago', exact: '10 Dec 2026, 14:05', to: 'Claude Code' }
	],
	machine: 'MacBook Pro',
	machineNote: 'This machine',
	started: { when: '2 days ago', exact: '10 Dec 2026, 14:05' },
	closed: null,
	work: { unfinished: 6, waiting: 2, fog: 3 },
	check: { due: false, writes: 18, every: 25, mins: 19, after: 60 },
	groups: [
		{
			label: 'Global',
			instructions: [
				{ id: 'i10', text: 'Track every commitment in Orc Notes before acting on it.', cadence: 'start', pending: 'Due at start, 2 h ago' },
				{ id: 'i20', text: 'Ask before adding a dependency or a third-party service.', cadence: 'every:20' }
			]
		},
		{
			label: 'Harness · T3 Code',
			instructions: [{ id: 'i30', text: 'Link each pull request you open to the thread.', cadence: 'start' }]
		},
		{
			label: 'Machine · MacBook Pro',
			instructions: [{ id: 'i40', text: 'Run the desktop tests through the test script, never against real data.', cadence: 'start' }]
		},
		{
			label: 'Workspace',
			instructions: [
				{ id: 'i1', text: "Use the glossary's terms in code, issues, and docs.", cadence: 'start', pending: 'Due at start, 2 h ago' },
				{ id: 'i2', text: 'Summarise what shipped in the session log before closing.', cadence: 'close' }
			]
		}
	]
};
const other = {
	...own,
	lastActive: '1 min ago',
	harness: { name: 'Pi', id: 'pi', since: '3 h ago' },
	history: [
		{ when: '3 h ago', exact: '12 Dec 2026, 08:31', from: 'Codex', to: 'Pi' },
		{ when: 'Yesterday', exact: '11 Dec 2026, 17:40', to: 'Codex' }
	],
	machine: 'Linux desktop',
	machineNote: 'Read-only',
	started: { when: 'Yesterday', exact: '11 Dec 2026, 17:40' },
	work: { unfinished: 3, waiting: 1, fog: 0 },
	check: { due: true, writes: 25, every: 25, mins: 42, after: 60 },
	groups: [
		{ label: 'Global', instructions: [{ ...own.groups[0].instructions[0], pending: 'Due at start, 3 h ago' }, own.groups[0].instructions[1]] },
		{ label: 'Harness · Pi', instructions: [{ id: 'i50', text: 'Keep replies to the user under ten lines.', cadence: 'start', pending: 'Due at start, 3 h ago' }] },
		{ label: 'Machine · Linux desktop', instructions: [] },
		{ label: 'Workspace', instructions: [{ ...own.groups[3].instructions[0], pending: 'Due at start, 3 h ago' }, own.groups[3].instructions[1]] }
	]
};

const variants = [
	{ name: '1-macos-light', platform: 'macos', scheme: 'light', width: 1280, data: own },
	{ name: '2-macos-dark', platform: 'macos', scheme: 'dark', width: 1280, data: own },
	{ name: '3-linux-light', platform: 'linux', scheme: 'light', width: 1280, data: own },
	{ name: '4-linux-dark', platform: 'linux', scheme: 'dark', width: 1280, data: own },
	{ name: '5-mid-1000-light', platform: 'macos', scheme: 'light', width: 1000, data: own },
	{ name: '6-narrow-375-light', platform: 'macos', scheme: 'light', width: 375, data: own, full: true },
	{ name: '7-narrow-375-dark', platform: 'linux', scheme: 'dark', width: 375, data: own, full: true },
	{ name: '8-other-machine-light', platform: 'macos', scheme: 'light', width: 1280, data: other, machine: '0193a1b2-0000-7000-8000-00000000000b' },
	{ name: '9-other-machine-dark', platform: 'linux', scheme: 'dark', width: 1280, data: other, machine: '0193a1b2-0000-7000-8000-00000000000b' }
];

const browser = await chromium.launch({ headless: true });
for (const v of variants) {
	const context = await browser.newContext({ colorScheme: v.scheme, deviceScaleFactor: 2, viewport: { width: v.width, height: 900 } });
	const page = await context.newPage();
	const path = v.machine
		? `/m/${v.machine}/w/orc-notes/session/lead/log`
		: `/w/orc-notes/session/orchestrator/log`;
	await page.goto(BASE + path + (v.platform === 'linux' ? '?platform=linux' : ''));
	await page.locator('[data-screen]').waitFor();
	await page.waitForLoadState('networkidle');
	await page.evaluate(() => document.fonts.ready);
	const leftover = await page.evaluate(
		({ scrub, exact, html, css, icons }) => {
			const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
			const nodes = [];
			while (walker.nextNode()) nodes.push(walker.currentNode);
			for (const n of nodes) {
				let t = n.nodeValue;
				for (const [a, b] of exact) if (t.trim() === a) t = t.replace(a, b);
				for (const [a, b] of scrub) t = t.split(a).join(b);
				n.nodeValue = t;
			}
			for (const el of document.body.querySelectorAll('*')) {
				for (const attr of ['aria-label', 'title', 'href', 'data-place']) {
					const val = el.getAttribute(attr);
					if (val == null) continue;
					let t = val;
					for (const [a, b] of scrub) t = t.split(a).join(b);
					el.setAttribute(attr, t);
				}
			}
			// The Overview in place of the Log, and its tab first in the row
			// (owner, round 2).
			const log = document.querySelector('.log');
			const holder = document.createElement('div');
			holder.innerHTML = html;
			log.replaceWith(holder.firstElementChild);
			const style = document.createElement('style');
			style.textContent = css + `
@container workspace-bar (max-width: 799.98px) {
	.bar.has-session .tabs { gap: var(--space-4); }
	.bar.has-session .tab .icon { display: none; }
}
@container workspace-bar (max-width: 599.98px) {
	.bar.has-session .tabs { display: none; }
	.bar.has-session .view-menu { display: block; }
}`;
			document.head.append(style);
			const logTab = [...document.querySelectorAll('nav.tabs a.tab')].find((a) => a.textContent.trim() === 'Log');
			if (logTab) {
				const tab = logTab.cloneNode(true);
				tab.querySelector('svg').outerHTML = icons.overview;
				tab.querySelector('span').textContent = 'Overview';
				logTab.classList.remove('on');
				logTab.removeAttribute('aria-current');
				for (const cls of logTab.classList) if (cls.startsWith('svelte-')) tab.classList.add(cls);
				tab.classList.add('on');
				logTab.parentElement.prepend(tab);
				// With a session chosen the row holds seven tabs, so it drops
				// its icons, then folds into the View menu, at a wider bar.
				logTab.parentElement.parentElement.classList.add('has-session');
			}
			for (const el of document.querySelectorAll('.view-menu button span, .view-menu button')) {
				for (const n of el.childNodes) if (n.nodeType === 3 && n.nodeValue.trim() === 'Log') n.nodeValue = n.nodeValue.replace('Log', 'Overview');
			}
			const vmIcon = document.querySelector('.view-menu button svg');
			if (vmIcon) { const k = [...vmIcon.classList]; vmIcon.outerHTML = icons.overview; }
			for (const el of document.querySelectorAll('nav[aria-label] li, nav[aria-label] span, nav[aria-label] a')) {
				if (el.children.length === 0 && el.textContent.trim() === 'lead log') el.textContent = 'lead overview';
			}
			const text = document.body.innerText + [...document.querySelectorAll('[href],[title],[aria-label]')].map((e) => (e.getAttribute('href') ?? '') + (e.getAttribute('title') ?? '') + (e.getAttribute('aria-label') ?? '')).join(' ');
			return ['hexsis', 'exaby73', 'Omarchy', 'orc-notes', 'orc_notes', 'orchestrator'].filter((w) => text.includes(w));
		},
		{ scrub, exact, html: overviewHtml(v.data), css: overviewCss, icons }
	);
	if (leftover.length) console.log(v.name, 'LEFTOVER', leftover);
	const fold = await page.evaluate(() => {
		const nav = document.querySelector('nav.tabs');
		const bar = nav.parentElement;
		const shown = getComputedStyle(nav).display !== 'none';
		const icons = shown && [...nav.querySelectorAll('.icon')].some((i) => getComputedStyle(i).display !== 'none');
		return { bar: bar.clientWidth, row: shown ? (icons ? 'tabs with icons' : 'tabs without icons') : 'View menu', first: nav.querySelector('a.tab span')?.textContent, overflow: bar.scrollWidth > bar.clientWidth };
	});
	console.log(v.name, JSON.stringify(fold));
	await page.waitForTimeout(300);
	if (v.full) {
		// The whole page at phone width: let the Overview's box grow so one
		// tall screenshot shows every group.
		const h = await page.evaluate(() => document.querySelector('.ov').scrollHeight + document.querySelector('.ov').getBoundingClientRect().top + 8);
		await page.setViewportSize({ width: v.width, height: Math.ceil(h) });
		await page.waitForTimeout(200);
	}
	await page.screenshot({ path: `${OUT}/${v.name}.png` });
	console.log('wrote', v.name);
	await context.close();
}
await browser.close();
