// The Kanban's column headings sit on one line even when a column holds more
// cards than fit (issue #145): its heading once shrank to make room for them.
import { expect, test } from '@playwright/test';
import { openView, platforms } from './support/open';

const boards: { name: string; extra: Record<string, string> }[] = [
	{ name: 'an unlinked workspace', extra: {} },
	{ name: 'a workspace linked on three machines', extra: { linked: '3' } }
];

for (const board of boards) {
	for (const platform of platforms) {
		test.describe(`Given the Kanban of ${board.name} on ${platform}`, () => {
			test("When one column's cards overflow it, then every column's heading is on the same line", async ({
				page
			}) => {
				await openView(page, '/w/orc-notes/kanban', platform, 1200, board.extra);
				await page.waitForFunction(() =>
					[...document.querySelectorAll('.column')].some((c) => c.scrollHeight > c.clientHeight)
				);
				const middles = await page.locator('.column h2').evaluateAll((headings) =>
					headings.map((heading) => {
						const box = heading.getBoundingClientRect();
						return box.top + box.height / 2;
					})
				);

				expect(middles).toEqual(middles.map(() => middles[0]));
			});
		});
	}
}
