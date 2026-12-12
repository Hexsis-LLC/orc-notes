// Renders docs/design/brand/menu-bar.svg into the macOS menu bar item's
// template image, src-tauri/icons/menu-bar-template.png: 36 px square, for
// the menu bar's 18 pt at 2x, on a transparent background, in headless
// Chromium, offscreen (close-to-menu-bar FR-006). Run from apps/desktop:
// `node scripts/render-menu-bar-icon.mjs`.
import { chromium } from '@playwright/test';
import { readFile } from 'node:fs/promises';
import { fileURLToPath } from 'node:url';

const here = (path) => fileURLToPath(new URL(path, import.meta.url));
const source = here('../../../docs/design/brand/menu-bar.svg');
const target = here('../src-tauri/icons/menu-bar-template.png');
const size = 36;

const svg = await readFile(source, 'utf8');
const browser = await chromium.launch();
try {
	const page = await browser.newPage({ viewport: { width: size, height: size } });
	const src = `data:image/svg+xml;base64,${Buffer.from(svg).toString('base64')}`;
	await page.setContent(
		`<style>html,body{margin:0;background:transparent}</style><img src="${src}" width="${size}" height="${size}" style="display:block">`
	);
	await page.locator('img').evaluate((img) => img.decode());
	await page.screenshot({ path: target, omitBackground: true });
	console.log(`wrote ${target}`);
} finally {
	await browser.close();
}
