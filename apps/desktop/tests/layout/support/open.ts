// Opening a view the way the layout tests see it: the dev fixtures' data, as
// one platform reports it, in a window of one width.
import type { Page } from '@playwright/test';

export type Platform = 'macos' | 'linux' | 'windows';

export const platforms: Platform[] = ['macos', 'linux', 'windows'];

/**
 * The widths every view is checked at (desktop-layout-linux FR-028): a phone,
 * the widths the bugs were reported at, and common window and screen widths up
 * to the owner's 1512 px screen.
 */
export const widths = [360, 480, 640, 720, 756, 768, 1000, 1024, 1200, 1280, 1512];

/** The window's height for every check: a laptop's usable height. */
export const height = 800;

/**
 * Opens `url` at `width` on `platform`, and waits until its data, fonts, and
 * first layout have settled.
 */
export async function openView(
	page: Page,
	url: string,
	platform: Platform,
	width: number,
	extra: Record<string, string> = {}
): Promise<void> {
	await page.setViewportSize({ width, height });
	const target = new URL(url, 'http://localhost');
	if (platform !== 'macos') target.searchParams.set('platform', platform);
	for (const [key, value] of Object.entries(extra)) target.searchParams.set(key, value);
	await page.goto(target.pathname + target.search);
	await page.locator('[data-screen]').waitFor();
	await page.waitForLoadState('networkidle');
	await page.evaluate(() => document.fonts.ready);
	await settle(page);
}

/** Waits for two frames, so a layout that data or fonts changed has drawn. */
export async function settle(page: Page): Promise<void> {
	await page.evaluate(
		() =>
			new Promise<void>((done) => requestAnimationFrame(() => requestAnimationFrame(() => done())))
	);
}

/**
 * Waits until no animation or transition runs, such as the drawer's 150 ms
 * slide, so geometry is read where things end up, with motion on as most
 * people have it.
 */
export async function motionDone(page: Page): Promise<void> {
	await page.waitForFunction(() => document.getAnimations().length === 0);
}
