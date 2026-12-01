// The workspace header as it narrows (desktop-layout-linux FR-013): tabs with
// icons, then tabs with words alone, then one View menu, with the sessions
// menu whole beside them.
import { expect, test } from '@playwright/test';
import { openView } from './support/open';

test.describe("Given a session's Log tab on Linux", () => {
	test('When the window is 1512 px wide, then the tabs show with their icons', async ({ page }) => {
		await openView(page, '/w/orc-notes/session/orchestrator/log', 'linux', 1512);

		await expect(
			page.getByRole('navigation', { name: 'Views' }).locator('svg').first()
		).toBeVisible();
	});

	test('When the window is 640 px wide, then the tabs show as words alone', async ({ page }) => {
		await openView(page, '/w/orc-notes/session/orchestrator/log', 'linux', 640);

		await expect(
			page.getByRole('navigation', { name: 'Views' }).locator('svg').first()
		).toBeHidden();
	});

	test('When the window is 360 px wide, then one View menu names the current tab', async ({
		page
	}) => {
		await openView(page, '/w/orc-notes/session/orchestrator/log', 'linux', 360);

		await expect(page.getByRole('button', { name: 'View: Log' })).toBeVisible();
	});

	test('When the window is 360 px wide, then the sessions menu shows whole', async ({ page }) => {
		await openView(page, '/w/orc-notes/session/orchestrator/log', 'linux', 360);
		const menu = await page.getByRole('button', { name: /orchestrator/ }).boundingBox();

		expect(menu!.x + menu!.width).toBeLessThanOrEqual(360 - 16);
	});
});
