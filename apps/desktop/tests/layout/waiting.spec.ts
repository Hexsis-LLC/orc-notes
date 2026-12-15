// Waiting on you's item header at every width (wake-triggers-deadlines
// FR-027): the meta line may go under the title, but each item's Copy link
// stays on its title's line, never alone on a line of its own.
import { expect, test } from '@playwright/test';
import { height, openView, settle, widths } from './support/open';

test.describe('Given Waiting on you on macos', () => {
	test(`When the window is resized from ${widths[0]} to ${widths.at(-1)} px, then each item's Copy link stays on its title's line`, async ({
		page
	}) => {
		await openView(page, '/waiting', 'macos', widths[0]);
		const off: Record<number, string[]> = {};
		for (const width of widths) {
			await page.setViewportSize({ width, height });
			await settle(page);
			const items = await page.locator('article header.item').evaluateAll((headers) =>
				headers.map((header) => {
					const middle = (el: Element) => {
						const box = el.getBoundingClientRect();
						return box.top + box.height / 2;
					};
					const title = header.querySelector('h3')!;
					const copy = header.querySelector('button')!;
					return {
						title: title.textContent!.trim(),
						apart: Math.abs(middle(title) - middle(copy))
					};
				})
			);
			const apart = items.filter((i) => i.apart > 2).map((i) => i.title);
			if (apart.length > 0) off[width] = apart;
		}

		expect(off).toEqual({});
	});
});
