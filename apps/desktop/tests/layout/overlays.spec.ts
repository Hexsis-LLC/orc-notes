// What opens over a view in a narrow window (desktop-layout-linux FR-015):
// the map's key at 640 px, the narrowest window that draws the canvas (the
// map shows a list below a 640 px column), and a toast at 360 px.
import { expect, test } from '@playwright/test';
import { layoutProblems } from './support/checks';
import { openView, settle } from './support/open';

test.use({ reducedMotion: 'reduce' });

test.describe('Given the map on Linux at 640 px', () => {
	test.beforeEach(async ({ page }) => openView(page, '/w/orc-notes/map', 'linux', 640));

	test('When its key is opened, then nothing sticks out or overlaps', async ({ page }) => {
		await page.getByRole('button', { name: 'Key' }).click();
		await settle(page);

		expect(await layoutProblems(page)).toEqual([]);
	});
});

test.describe('Given the list on Linux at 360 px', () => {
	test.beforeEach(async ({ page }) => openView(page, '/w/orc-notes/list', 'linux', 360));

	test('When a link is copied, then the toast fits inside the window', async ({ page }) => {
		await page
			.getByRole('main')
			.locator('header')
			.getByRole('button', { name: /^Copy link/ })
			.click();
		const toasts = page.getByRole('region', { name: 'Notifications' });
		await toasts.getByText('Link copied').first().waitFor();
		const box = await toasts.boundingBox();

		expect([box!.x >= 0, box!.x + box!.width <= 360]).toEqual([true, true]);
	});
});
