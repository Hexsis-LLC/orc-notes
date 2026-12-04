// Screenshots the prototype in headless Chromium, offscreen: every state, in
// light and dark, at 360 px and 1200 px. Run from the repository root:
//   node docs/design/prototypes/workspace-delete/shoot.mjs
// It loads Playwright from the desktop app's devDependencies, opens the page
// over file://, and writes PNGs into screens/. Nothing is served or opened on
// the desktop.
import { createRequire } from 'node:module';
import { mkdirSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const require = createRequire(join(here, '../../../../apps/desktop/package.json'));
const { chromium } = require('@playwright/test');

const states = [
	'list',
	'dialog-empty',
	'dialog-matched',
	'dialog-refused',
	'toasts',
	'sync-refused',
	'sync-abandon'
];
const widths = [360, 1200];
const themes = ['light', 'dark'];
const out = join(here, 'screens');
mkdirSync(out, { recursive: true });

const browser = await chromium.launch();
try {
	for (const theme of themes) {
		for (const width of widths) {
			const page = await browser.newPage({
				viewport: { width, height: 760 },
				colorScheme: theme,
				deviceScaleFactor: 2
			});
			for (const state of states) {
				const url = `${pathToFileURL(join(here, 'index.html')).href}?state=${state}`;
				await page.goto(url);
				await page.evaluate(() => document.fonts.ready);
				await page.screenshot({ path: join(out, `${state}-${width}-${theme}.png`) });
			}
			await page.close();
		}
	}
} finally {
	await browser.close();
}
