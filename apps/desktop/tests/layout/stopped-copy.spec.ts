// A copy of another machine that stopped with the long reason 0.5.0 gave
// (issue #114): Settings › Sync's Copies stopped row and the Other machines
// page say it in one line, with the reason collapsed under Details, and at a
// phone's width and a wide screen's nothing runs past the card, closed or
// open.
import { expect, test } from '@playwright/test';
import { problemsAtEachWidth } from './support/checks';
import { openView, platforms } from './support/open';

const views = [
	{ name: 'Settings', url: '/about' },
	{ name: 'Other machines', url: '/machines' }
];

for (const view of views) {
	for (const platform of platforms) {
		test.describe(`Given ${view.name} on ${platform} with a copy stopped at a long reason`, () => {
			test.beforeEach(async ({ page }) =>
				openView(page, view.url, platform, 360, { sync: 'stopped' })
			);

			test('When it is read at 360 and 1200 px, then nothing scrolls the page, sticks out, or overlaps', async ({
				page
			}) => {
				expect(await problemsAtEachWidth(page, [360, 1200])).toEqual({});
			});

			test('When its Details are open at 360 and 1200 px, then nothing scrolls the page, sticks out, or overlaps', async ({
				page
			}) => {
				await page.getByText('Details', { exact: true }).click();

				expect(await problemsAtEachWidth(page, [360, 1200])).toEqual({});
			});

			test('When its Details are open, then the reason wraps inside the card', async ({ page }) => {
				await page.getByText('Details', { exact: true }).click();
				const reason = page.getByLabel('Why the copy of MacBook Pro stopped');
				const { scrollWidth, clientWidth } = await reason.evaluate((pre) => ({
					scrollWidth: pre.scrollWidth,
					clientWidth: pre.clientWidth
				}));

				expect(scrollWidth).toBeLessThanOrEqual(clientWidth);
			});
		});
	}
}
