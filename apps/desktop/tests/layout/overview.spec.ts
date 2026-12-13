// A session's Overview tab (session-overview-harness NFR-003, AC-012): at every
// width, light and dark, on macOS and Linux, nothing scrolls the page, sticks
// out, or overlaps; wide, its groups pair up as the approved prototype shows
// them, and narrow, they stack in its order.
import { expect, test, type Page } from '@playwright/test';
import { problemsAtEachWidth } from './support/checks';
import { openView, platforms, widths } from './support/open';

const OVERVIEW = '/w/orc-notes/session/orchestrator/overview';

/** The groups in the order the approved prototype shows them. */
const groups = ['Harness', 'Basics', 'Its work', 'Context check', 'Instructions'];

const boxOf = async (page: Page, name: string) =>
	(await page.getByRole('region', { name, exact: true }).boundingBox())!;

for (const colorScheme of ['light', 'dark'] as const) {
	test.describe(`In ${colorScheme} mode`, () => {
		test.use({ colorScheme });

		for (const platform of platforms) {
			test(`Given the Overview on ${platform}, when the window is resized from ${widths[0]} to ${widths.at(-1)} px, then at no width does anything scroll the page, stick out, or overlap`, async ({
				page
			}) => {
				await openView(page, OVERVIEW, platform, widths[0]);

				expect(await problemsAtEachWidth(page, widths)).toEqual({});
			});
		}
	});
}

test.describe('Given the Overview on macOS at 1280 px', () => {
	test.beforeEach(async ({ page }) => openView(page, OVERVIEW, 'macos', 1280));

	test('Then Harness and Basics sit side by side', async ({ page }) => {
		const [harness, basics] = [await boxOf(page, 'Harness'), await boxOf(page, 'Basics')];

		expect([basics.y, basics.x > harness.x]).toEqual([harness.y, true]);
	});

	test('Then Its work and Context check sit side by side', async ({ page }) => {
		const [work, check] = [await boxOf(page, 'Its work'), await boxOf(page, 'Context check')];

		expect([check.y, check.x > work.x]).toEqual([work.y, true]);
	});
});

test.describe('Given the Overview on macOS at 360 px', () => {
	test.beforeEach(async ({ page }) => openView(page, OVERVIEW, 'macos', 360));

	test("Then its groups stack in the prototype's order", async ({ page }) => {
		const tops: number[] = [];
		for (const name of groups) tops.push((await boxOf(page, name)).y);

		// Each starts below the one before it: none sits beside another.
		expect(tops.slice(1).every((top, i) => top > tops[i])).toBe(true);
	});
});
