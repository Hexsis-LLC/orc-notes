// What keeps old changes on the sync service (prune-old-work FR-006), in
// Settings › Sync: its longest words, at a phone's width and a wide screen's.
import { expect, test } from '@playwright/test';
import { problemsAtEachWidth } from './support/checks';
import { openView } from './support/open';

for (const held of ['mixed', 'refused']) {
	test.describe(`Given Settings with old changes held back (${held})`, () => {
		test.beforeEach(async ({ page }) => {
			await openView(page, '/about', 'macos', 360, { 'old-changes': held });
			await expect(page.getByText('Old changes', { exact: true })).toBeVisible();
		});

		test('When it is read at 360 and 1200 px, then nothing scrolls the page, sticks out, or overlaps', async ({
			page
		}) => {
			expect(await problemsAtEachWidth(page, [360, 1200])).toEqual({});
		});
	});
}
