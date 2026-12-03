// What moves after a view switch (desktop-layout-linux FR-026, AC-008): only
// the documented motion, the 220 ms open or back transition and the 1.5 s
// highlight on the place Back returns to. Once that ends, no animation runs,
// nothing shifts, and the window has nothing to scroll, so no scroll bar
// shows for it.
import { expect, test, type Page } from '@playwright/test';
import { openView, settle } from './support/open';

type Watch = { animations: string[]; moved: boolean; scrolls: boolean };

const switches: [string, string, (page: Page) => Promise<unknown>][] = [
	['Workspaces', '/waiting', (page) => page.locator('aside a[href="/"]').click()],
	['Waiting on you', '/', (page) => page.locator('aside a[href="/waiting"]').click()],
	['Settings', '/', (page) => page.locator('aside a[href="/about"]').click()],
	['a workspace', '/', (page) => page.locator('aside a[href="/w/orc-notes"]').click()],
	[
		'the map tab',
		'/w/orc-notes/list',
		(page) =>
			page.getByRole('navigation', { name: 'Views' }).getByRole('link', { name: 'Map' }).click()
	],
	[
		'an entry',
		'/w/orc-notes/list',
		(page) => page.locator('a[href="/w/orc-notes/entry/e13"]').click()
	]
];

for (const [to, from, go] of switches) {
	test.describe(`Given ${from} on Linux at 1200 px`, () => {
		let watched: Watch;

		test.beforeEach(async ({ page }) => {
			await openView(page, from, 'linux', 1200);
			await go(page);
			await arrives(page, from);
			watched = await watch(page, 1100);
		});

		test(`When ${to} opens, then no animation runs once its transition ends`, () => {
			expect(watched.animations).toEqual([]);
		});

		test(`When ${to} opens, then nothing moves once its transition ends`, () => {
			expect(watched.moved).toBe(false);
		});

		test(`When ${to} opens, then the window has nothing to scroll`, () => {
			expect(watched.scrolls).toBe(false);
		});
	});
}

test.describe('Given an entry opened from the list on Linux at 1200 px', () => {
	test('When Back returns to the list, then only the return highlight runs, and it ends within 1.5 s', async ({
		page
	}) => {
		await openView(page, '/w/orc-notes/list', 'linux', 1200);
		await page.locator('a[href="/w/orc-notes/entry/e13"]').click();
		await page.waitForURL(/entry\/e13/);
		await page.waitForTimeout(400);
		await page.goBack();
		await page.waitForTimeout(400);
		const during = await names(page);
		await page.waitForTimeout(1500);

		expect([during.every((name) => name === 'returned'), await names(page)]).toEqual([true, []]);
	});
});

/**
 * Waits until the page that left `from` has arrived and its open transition
 * has ended: the address has changed, its data has loaded, and the still copy
 * of the page it opened from, which the transition takes away once it has
 * run, is gone. The 220 ms transition starts only once the new page has
 * loaded, which on a busy machine can be well after the click, so a fixed
 * wait would catch it running. A transition that never ends fails the wait,
 * and any other animation is left for the test to see.
 */
async function arrives(page: Page, from: string): Promise<void> {
	await page.waitForURL((url) => url.pathname !== from);
	await page.waitForLoadState('networkidle');
	await page.waitForFunction(
		() => !document.querySelector('body > [inert][aria-hidden="true"]'),
		undefined,
		{ timeout: 5_000 }
	);
	await settle(page);
}

/** The names of the animations running now. */
function names(page: Page): Promise<string[]> {
	return page.evaluate(() =>
		document.getAnimations().map((a) => (a as CSSAnimation).animationName ?? 'script')
	);
}

/**
 * Watches the page for `ms`: the animations that ran, whether any element
 * of the screen moved or resized, and whether the window could scroll.
 */
function watch(page: Page, ms: number): Promise<Watch> {
	return page.evaluate(async (ms) => {
		const shape = () =>
			[...(document.querySelector('[data-screen]')?.querySelectorAll('*') ?? [])]
				.map((element) => {
					const box = element.getBoundingClientRect();
					return `${box.x},${box.y},${box.width},${box.height}`;
				})
				.join('|');
		const animations = new Set<string>();
		const first = shape();
		let moved = false;
		const end = performance.now() + ms;
		while (performance.now() < end) {
			for (const a of document.getAnimations())
				animations.add((a as CSSAnimation).animationName ?? 'script');
			if (shape() !== first) moved = true;
			await new Promise((done) => setTimeout(done, 50));
		}
		const root = document.scrollingElement ?? document.documentElement;
		return {
			animations: [...animations],
			moved,
			scrolls: root.scrollHeight > innerHeight || root.scrollWidth > innerWidth
		};
	}, ms);
}
