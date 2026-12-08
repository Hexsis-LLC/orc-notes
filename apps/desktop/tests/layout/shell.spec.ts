// The app shell at every width (desktop-layout-linux FR-002 to FR-010): the
// top band on each platform, the sidebar as a drawer below 720 px with its
// keys, and a toolbar that keeps the breadcrumb.
import { expect, test, type Locator, type Page } from '@playwright/test';
import { layoutProblems } from './support/checks';
import { motionDone, openView, platforms, settle } from './support/open';

// These run with motion on, as most people have it: the drawer slides in over
// 150 ms, and a test that reads geometry first waits for the slide to end.

test.describe('Given the workspace cards on Linux at 1200 px', () => {
	test.beforeEach(async ({ page }) => openView(page, '/', 'linux', 1200));

	test('Then Open reference sits in the top band, centred on the toolbar', async ({ page }) => {
		const field = await box(openReference(page));
		const toolbar = await box(toolbarOf(page));

		expect(field.y + field.height / 2).toBeCloseTo(toolbar.y + toolbar.height / 2, 0);
	});
});

test.describe('Given the workspace cards on macOS at 1200 px', () => {
	test.beforeEach(async ({ page }) => openView(page, '/', 'macos', 1200));

	test("Then Open reference starts below the traffic lights' 52 px band", async ({ page }) => {
		expect((await box(openReference(page))).y).toBeGreaterThanOrEqual(52);
	});
});

for (const platform of platforms) {
	const commandKey = platform === 'macos' ? 'Meta' : 'Control';

	test.describe(`Given the list on ${platform} at 640 px`, () => {
		test.beforeEach(async ({ page }) => openView(page, '/w/orc-notes/list', platform, 640));

		test('Then the sidebar is away', async ({ page }) => {
			await expect(sidebar(page)).toBeHidden();
		});

		test("Then the Menu button carries the sidebar's waiting count", async ({ page }) => {
			const count = await sidebar(page).locator('.badge').first().textContent();

			await expect(toolbarMenu(page)).toHaveAccessibleName(
				`Menu, ${count?.replace(/\D/g, '')} waiting on you`
			);
		});

		test.describe('When the Menu button is pressed', () => {
			test.beforeEach(async ({ page }) => {
				await toolbarMenu(page).click();
				await settle(page);
			});

			test('Then Open reference has focus while the drawer slides in', async ({ page }) => {
				await expect(page.getByRole('textbox', { name: 'Open reference' })).toBeFocused();
			});

			test('Then the open drawer is named as a modal dialog', async ({ page }) => {
				await expect(page.getByRole('dialog', { name: 'Sidebar' })).toHaveAttribute(
					'aria-modal',
					'true'
				);
			});
		});

		test.describe('When the Menu button is pressed and the drawer has slid in', () => {
			test.beforeEach(async ({ page }) => {
				await toolbarMenu(page).click();
				await motionDone(page);
			});

			test('Then the sidebar shows over the main column', async ({ page }) => {
				await expect(sidebar(page)).toBeVisible();
			});

			test('Then nothing in the drawer sticks out, overlaps, or reads cut off', async ({
				page
			}) => {
				expect(await layoutProblems(page)).toEqual([]);
			});

			test("Then the drawer's Menu button sits where the toolbar's does", async ({ page }) => {
				const inDrawer = await box(drawerMenu(page));
				const inToolbar = await box(page.locator('[data-menu-button="toolbar"]'));

				expect([inDrawer.x, inDrawer.y]).toEqual([inToolbar.x, inToolbar.y]);
			});

			test('Then Tab stays in the drawer', async ({ page }) => {
				const outside: string[] = [];
				for (let i = 0; i < 30; i++) {
					await page.keyboard.press('Tab');
					const where = await page.evaluate(() =>
						document.activeElement?.closest('#sidebar') ? null : document.activeElement?.outerHTML
					);
					if (where) outside.push(where.slice(0, 80));
				}

				expect(outside).toEqual([]);
			});
		});

		test.describe('When Esc is pressed in the open drawer', () => {
			test.beforeEach(async ({ page }) => {
				await toolbarMenu(page).click();
				await settle(page);
				await page.keyboard.press('Escape');
				await settle(page);
			});

			test('Then the drawer closes', async ({ page }) => {
				await expect(sidebar(page)).toBeHidden();
			});

			test("Then the toolbar's Menu button has focus", async ({ page }) => {
				await expect(toolbarMenu(page)).toBeFocused();
			});

			test('Then the page stays where it was', async ({ page }) => {
				expect(new URL(page.url()).pathname).toBe('/w/orc-notes/list');
			});
		});

		test(`When ${commandKey}+L is pressed, then the drawer opens on Open reference`, async ({
			page
		}) => {
			await page.keyboard.press(`${commandKey}+KeyL`);

			await expect(page.getByRole('textbox', { name: 'Open reference' })).toBeFocused();
		});

		test('When a workspace in the drawer is followed, then the drawer closes', async ({ page }) => {
			await toolbarMenu(page).click();
			await sidebar(page).getByRole('link', { name: 'skills' }).click();
			await page.waitForURL(/\/w\/skills\//);
			await settle(page);

			await expect(sidebar(page)).toBeHidden();
		});

		test('When the scrim beside the drawer is clicked, then the drawer closes', async ({
			page
		}) => {
			await toolbarMenu(page).click();
			await page.mouse.click(620, 400);
			await settle(page);

			await expect(sidebar(page)).toBeHidden();
		});

		test.describe('When the drawer is open and the window widens to 1024 px', () => {
			test.beforeEach(async ({ page }) => {
				await toolbarMenu(page).click();
				await page.setViewportSize({ width: 1024, height: 800 });
				await settle(page);
			});

			test('Then the sidebar is back beside the main column', async ({ page }) => {
				expect((await box(page.getByRole('main'))).x).toBeGreaterThanOrEqual(240);
			});

			test('Then the Menu button is gone', async ({ page }) => {
				await expect(page.locator('[data-menu-button]')).toHaveCount(0);
			});

			test('Then the main column takes clicks again', async ({ page }) => {
				await expect(page.getByRole('main')).not.toHaveAttribute('inert');
			});
		});
	});
}

test.describe('Given the list on macOS at 640 px', () => {
	test.beforeEach(async ({ page }) => openView(page, '/w/orc-notes/list', 'macos', 640));

	test("Then the toolbar's first icon starts past the traffic lights", async ({ page }) => {
		const menu = await box(toolbarMenu(page));

		// The icon starts 6 px inside its 28 px button: at the 84 px inset.
		expect(menu.x + 6).toBe(84);
	});
});

test.describe('Given the list on Linux at 640 px', () => {
	test.beforeEach(async ({ page }) => openView(page, '/w/orc-notes/list', 'linux', 640));

	test("Then the toolbar's first icon starts on the gutter", async ({ page }) => {
		expect((await box(toolbarMenu(page))).x + 6).toBe(24);
	});
});

for (const platform of platforms) {
	test.describe(`Given an entry two levels deep on ${platform} at 360 px`, () => {
		test.beforeEach(async ({ page }) => openView(page, '/w/orc-notes/entry/e30', platform, 360));

		test('Then the breadcrumb still shows the current crumb', async ({ page }) => {
			const current = page
				.getByRole('navigation', { name: 'Breadcrumb' })
				.locator('[aria-current="page"]');

			expect((await box(current)).width).toBeGreaterThan(24);
		});

		test('Then Copy link shows its icon alone and keeps its name', async ({ page }) => {
			const copy = toolbarOf(page).getByRole('button', { name: /^Copy link/ });

			expect([(await box(copy)).width, await copy.isVisible()]).toEqual([28, true]);
		});

		test('Then Forward is still in the toolbar for the keyboard', async ({ page }) => {
			await expect(toolbarOf(page).getByRole('button', { name: 'Forward' })).toBeVisible();
		});

		test('Then the levels folded out of the breadcrumb are still in its menu', async ({ page }) => {
			await expect(
				page
					.getByRole('navigation', { name: 'Breadcrumb' })
					.getByRole('button', { name: /more level/ })
			).toBeVisible();
		});

		test('Then the gutter is 16 px', async ({ page }) => {
			const gutter = await page.evaluate(() =>
				getComputedStyle(document.documentElement).getPropertyValue('--gutter').trim()
			);

			expect(gutter).toBe('16px');
		});
	});
}

test.describe('Given the list on Linux at 720 px', () => {
	test.beforeEach(async ({ page }) => openView(page, '/w/orc-notes/list', 'linux', 720));

	test('Then the sidebar shows beside the main column, with no Menu button', async ({ page }) => {
		await expect(sidebar(page)).toBeVisible();
		await expect(page.locator('[data-menu-button]')).toHaveCount(0);
	});
});

// The update the last check found sits above Settings as one of the
// sidebar's own items, on its edges and at its height.
test.describe('Given a newer release found, on macOS at 1200 px', () => {
	test.beforeEach(async ({ page }) => openView(page, '/', 'macos', 1200, { update: 'newer' }));

	test('Then the offer lines up with Settings: its left edge, width, and height', async ({
		page
	}) => {
		const offer = await box(sidebar(page).getByRole('link', { name: /^Update to/ }));
		const settings = await box(sidebar(page).getByRole('link', { name: /^Settings/ }));

		expect([offer.x, offer.width, offer.height]).toEqual([
			settings.x,
			settings.width,
			settings.height
		]);
	});

	test('Then the offer sits 2 px above Settings, as the items above do', async ({ page }) => {
		const offer = await box(sidebar(page).getByRole('link', { name: /^Update to/ }));
		const settings = await box(sidebar(page).getByRole('link', { name: /^Settings/ }));

		expect(settings.y - (offer.y + offer.height)).toBe(2);
	});
});

function sidebar(page: Page): Locator {
	return page.locator('#sidebar');
}

function toolbarMenu(page: Page): Locator {
	return toolbarOf(page).getByRole('button', { name: /^Menu/ });
}

/** The toolbar: the header at the top of the main column. */
function toolbarOf(page: Page): Locator {
	return page.getByRole('main').locator('header').first();
}

function drawerMenu(page: Page): Locator {
	return sidebar(page).getByRole('button', { name: /^Menu/ });
}

/** Open reference's field: the box it draws, not the bare input inside it. */
function openReference(page: Page): Locator {
	return page.locator('label', { has: page.getByRole('textbox', { name: 'Open reference' }) });
}

async function box(
	locator: Locator
): Promise<{ x: number; y: number; width: number; height: number }> {
	const found = await locator.boundingBox();
	if (!found) throw new Error('not laid out');
	return found;
}
