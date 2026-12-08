// The sidebar's width beside the main column: its handle resizes it, the
// main column follows, and the width is remembered. The main column always
// keeps 480 px, and from 720 px up every view still fits beside the widest
// and the narrowest sidebar. Below 720 px the sidebar is a drawer of its own
// width, with no handle.
import { expect, test, type Locator, type Page } from '@playwright/test';
import { problemsAtEachWidth } from './support/checks';
import { openView, platforms, settle, widths } from './support/open';

for (const platform of platforms) {
	test.describe(`Given the list on ${platform} at 1200 px`, () => {
		test.beforeEach(async ({ page }) => openView(page, '/w/orc-notes/list', platform, 1200));

		test('When the handle is dragged 100 px right, then the main column follows before it is let go', async ({
			page
		}) => {
			await dragHandle(page, 100, { release: false });

			expect((await box(page.getByRole('main'))).x).toBe(340);
		});

		test('When the handle is dragged 100 px right and the app opens again, then the sidebar is 340 px wide', async ({
			page
		}) => {
			await dragHandle(page, 100);
			await openView(page, '/w/orc-notes/list', platform, 1200);

			expect((await box(sidebar(page))).width).toBe(340);
		});

		test("When the handle is dragged left across the sidebar's labels, then no text is selected", async ({
			page
		}) => {
			await dragHandle(page, -200);

			expect(await page.evaluate(() => window.getSelection()?.toString() ?? '')).toBe('');
		});

		test('Then the handle carries the resize cursor', async ({ page }) => {
			expect(await handle(page).evaluate((h) => getComputedStyle(h).cursor)).toBe('col-resize');
		});
	});
}

test.describe('Given the sidebar made 420 px wide, in a 760 px window', () => {
	test.beforeEach(async ({ page }) => {
		await rememberWidth(page, 420);
		await openView(page, '/w/orc-notes/list', 'macos', 760);
	});

	test('Then the main column keeps 480 px', async ({ page }) => {
		expect((await box(page.getByRole('main'))).width).toBe(480);
	});

	test("Then the handle's widest is the window's 280 px", async ({ page }) => {
		await expect(handle(page)).toHaveAttribute('aria-valuemax', '280');
	});

	test.describe('When the window widens to 1200 px', () => {
		test.beforeEach(async ({ page }) => {
			await page.setViewportSize({ width: 1200, height: 800 });
			await settle(page);
		});

		test('Then the sidebar is back to the chosen 420 px', async ({ page }) => {
			expect((await box(sidebar(page))).width).toBe(420);
		});

		test("Then the handle's widest follows the window to 420 px", async ({ page }) => {
			await expect(handle(page)).toHaveAttribute('aria-valuemax', '420');
		});
	});

	test('When End is pressed on the handle and the window widens to 1200 px, then the sidebar is still 420 px', async ({
		page
	}) => {
		await handle(page).focus();
		await page.keyboard.press('End');
		await page.setViewportSize({ width: 1200, height: 800 });
		await settle(page);

		expect((await box(sidebar(page))).width).toBe(420);
	});
});

test.describe('Given the list at 640 px', () => {
	test.beforeEach(async ({ page }) => openView(page, '/w/orc-notes/list', 'macos', 640));

	test('Then the sidebar has no width handle', async ({ page }) => {
		await expect(page.getByRole('separator', { name: 'Sidebar width' })).toHaveCount(0);
	});
});

const besideWidths = widths.filter((width) => width >= 720);

for (const width of [420, 200]) {
	for (const url of ['/', '/w/orc-notes/list', '/w/orc-notes/entry/e30']) {
		for (const platform of platforms) {
			test.describe(`Given ${url} on ${platform} with the sidebar ${width} px wide`, () => {
				test(`When the window is resized from ${besideWidths[0]} to ${besideWidths.at(-1)} px, then at no width does anything scroll the page, stick out, or overlap`, async ({
					page
				}) => {
					await rememberWidth(page, width);
					await openView(page, url, platform, besideWidths[0]);

					expect(await problemsAtEachWidth(page, besideWidths)).toEqual({});
				});
			});
		}
	}
}

function sidebar(page: Page): Locator {
	return page.locator('#sidebar');
}

function handle(page: Page): Locator {
	return page.getByRole('separator', { name: 'Sidebar width' });
}

/** Drags the handle `by` px sideways from its centre, letting go unless told not to. */
async function dragHandle(page: Page, by: number, { release = true } = {}): Promise<void> {
	const at = await box(handle(page));
	const x = at.x + at.width / 2;
	await page.mouse.move(x, 400);
	await page.mouse.down();
	await page.mouse.move(x + by, 400, { steps: 5 });
	if (release) await page.mouse.up();
	await settle(page);
}

/** Stores a sidebar width before the app reads it, as a past session would have. */
async function rememberWidth(page: Page, width: number): Promise<void> {
	await page.addInitScript(
		(stored) => localStorage.setItem('orcnotes.sidebarWidth', stored),
		String(width)
	);
}

async function box(
	locator: Locator
): Promise<{ x: number; y: number; width: number; height: number }> {
	const found = await locator.boundingBox();
	if (!found) throw new Error('not laid out');
	return found;
}
