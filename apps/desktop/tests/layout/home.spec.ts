// Home at the reported widths (desktop-layout-linux FR-011, FR-012, AC-002):
// whole names and paths beside the metrics, Waiting on you below the cards
// when narrow, and its heading on one line.
import { expect, test } from '@playwright/test';
import { layoutProblems } from './support/checks';
import { openView, settle } from './support/open';

test.describe('Given the workspace cards on Linux at 1200 px', () => {
	test.beforeEach(async ({ page }) => openView(page, '/', 'linux', 1200));

	test("Then every workspace's name and path show whole", async ({ page }) => {
		const cut = await page
			.locator('article')
			.evaluateAll((cards) =>
				cards.flatMap((card) =>
					[...card.querySelectorAll('h2, .path')]
						.filter((text) => text.scrollWidth > text.clientWidth)
						.map((text) => text.textContent)
				)
			);

		expect(cut).toEqual([]);
	});

	test('Then Waiting on you sits beside the cards', async ({ page }) => {
		const cards = await page.getByRole('region', { name: 'Workspaces' }).boundingBox();
		const queue = await page.getByRole('heading', { name: /^Waiting on you/ }).boundingBox();

		expect(queue!.x).toBeGreaterThan(cards!.x + cards!.width);
	});
});

for (const width of [720, 756, 1000]) {
	test.describe(`Given the workspace cards on Linux at ${width} px`, () => {
		test.beforeEach(async ({ page }) => openView(page, '/', 'linux', width));

		test('Then Waiting on you comes below the cards, at their width', async ({ page }) => {
			const cards = await page.getByRole('region', { name: 'Workspaces' }).boundingBox();
			const queue = await page.getByRole('heading', { name: /^Waiting on you/ }).boundingBox();

			expect([queue!.y > cards!.y + cards!.height, queue!.x]).toEqual([true, cards!.x]);
		});

		test('Then the Waiting on you heading is one line', async ({ page }) => {
			const heading = await page.getByRole('heading', { name: /^Waiting on you/ }).boundingBox();

			expect(heading!.height).toBe(24);
		});
	});
}

test.describe('Given Waiting on you on Linux', () => {
	for (const width of [360, 720, 756]) {
		test(`When the window is ${width} px wide, then its heading is one line`, async ({ page }) => {
			await openView(page, '/waiting', 'linux', width);
			await settle(page);
			const heading = await page
				.getByRole('heading', { name: 'Waiting on you', level: 1 })
				.boundingBox();

			expect(heading!.height).toBe(28);
		});
	}
});

// workspace-locations FR-006: the machines a workspace is on, expanded.
for (const platform of ['macos', 'linux'] as const) {
	for (const width of [360, 480, 720, 1200]) {
		test.describe(`Given a card's machines expanded on ${platform} at ${width} px`, () => {
			test.beforeEach(async ({ page }) => {
				await openView(page, '/', platform, width);
				await page.getByRole('button', { name: /On 3 machines/ }).click();
				await settle(page);
			});

			test('Then the layout has no problems', async ({ page }) => {
				expect(await layoutProblems(page)).toEqual([]);
			});

			test("Then every row's path starts at the same edge", async ({ page }) => {
				const edges = await page
					.locator('.places .where')
					.evaluateAll((cells) => cells.map((cell) => Math.round(cell.getBoundingClientRect().x)));

				expect(new Set(edges).size).toBe(1);
			});
		});
	}
}
