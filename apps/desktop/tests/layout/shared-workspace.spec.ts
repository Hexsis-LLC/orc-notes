// A workspace shared with four machines, two with long names, and Settings ›
// Sync holding every kind of sync conflict and two workspaces whose sync
// stopped (sync-service FR-042): at every width nothing scrolls the page,
// sticks out, or overlaps.
import { expect, test } from '@playwright/test';
import { problemsAtEachWidth } from './support/checks';
import { openView, platforms, settle, widths } from './support/open';

const review = 'quarterly-security-review-2026';
const views = [
	{ name: 'the workspace cards', url: '/' },
	{ name: 'Waiting on you', url: '/waiting' },
	{ name: 'the list', url: '/w/orc-notes/list' },
	{ name: 'Kanban', url: '/w/orc-notes/kanban' },
	{ name: 'the map', url: '/w/orc-notes/map' },
	{ name: "another machine's session's map", url: `/w/orc-notes/map/session/${review}` },
	{ name: 'the activity feed', url: '/w/orc-notes/activity' },
	{ name: "another machine's session's Overview", url: `/w/orc-notes/session/${review}/overview` },
	{ name: "another machine's session's Log", url: `/w/orc-notes/session/${review}/log` },
	{ name: "another machine's entry", url: '/w/orc-notes/entry/e36' },
	{ name: 'an entry with a version not final', url: '/w/orc-notes/entry/e30' },
	{ name: 'a version not final', url: '/w/orc-notes/entry/e30/version/2' },
	{ name: 'a comparison', url: '/w/orc-notes/entry/e30/compare/1..2' }
];

for (const view of views) {
	for (const platform of platforms) {
		test.describe(`Given ${view.name} of a workspace shared with four machines on ${platform}`, () => {
			test('When the window is resized through every width, then nothing scrolls the page, sticks out, or overlaps', async ({
				page
			}) => {
				await openView(page, view.url, platform, widths[0], { shared: 'many' });

				expect(await problemsAtEachWidth(page, widths)).toEqual({});
			});
		});
	}
}

/** Views that name another machine's session, and the elements that do. */
const naming = [
	{ name: 'the list', url: '/w/orc-notes/list', at: '.row .session' },
	{ name: 'Kanban', url: '/w/orc-notes/kanban', at: '.card .session' },
	{ name: 'the activity feed', url: '/w/orc-notes/activity', at: '.row .session' },
	{ name: "another machine's session's map", url: `/w/orc-notes/map/session/${review}`, at: 'h2' }
];

for (const view of naming) {
	test.describe(`Given ${view.name} of a workspace shared with four machines`, () => {
		test('When the window is 360 px wide, then no machine a session runs on is cut off', async ({
			page
		}) => {
			await openView(page, view.url, 'macos', 360, { shared: 'many' });
			const named = page.locator(view.at).filter({ has: page.locator('.on-machine') });
			await expect(named.first()).toBeVisible();

			const cut = await named.evaluateAll((all) =>
				all.filter((one) => one.scrollWidth > one.clientWidth).map((one) => one.textContent)
			);

			expect(cut).toEqual([]);
		});
	});
}

test.describe("Given a shared workspace's card with its machines expanded", () => {
	test('When the window is resized through every width, then nothing scrolls the page, sticks out, or overlaps', async ({
		page
	}) => {
		await openView(page, '/', 'macos', widths[0], { shared: 'many' });
		await page.getByRole('button', { name: /^On 5 machines/ }).click();
		await settle(page);

		expect(await problemsAtEachWidth(page, widths)).toEqual({});
	});
});

test.describe("Given a shared workspace's sessions menu, open", () => {
	test('When the window is resized through every width, then nothing scrolls the page, sticks out, or overlaps', async ({
		page
	}) => {
		await openView(page, '/w/orc-notes/activity', 'macos', widths[0], { shared: 'many' });
		await page.getByRole('button', { name: /All sessions/ }).click();
		await settle(page);
		// The open menu covers the page under it, so only the menu's own box counts.
		const sticksOut: number[] = [];
		for (const width of widths) {
			await page.setViewportSize({ width, height: 800 });
			await settle(page);
			const box = (await page.locator('#sessions-panel').boundingBox())!;
			if (box.x < 0 || box.x + box.width > width) sticksOut.push(width);
		}

		expect(sticksOut).toEqual([]);
	});
});

for (const platform of platforms) {
	test.describe(`Given Settings on ${platform} with sync conflicts and stopped workspaces`, () => {
		test.beforeEach(({ page }) => openView(page, '/about', platform, 360, { sync: 'conflicts' }));

		test('When it is read at every width, then nothing scrolls the page, sticks out, or overlaps', async ({
			page
		}) => {
			expect(await problemsAtEachWidth(page, widths)).toEqual({});
		});

		test('When every conflict and its Details are open, then nothing scrolls the page, sticks out, or overlaps', async ({
			page
		}) => {
			await page.getByRole('button', { name: 'Show 2 more' }).click();
			for (const details of await page.getByText('Details', { exact: true }).all())
				await details.click();
			await settle(page);

			expect(await problemsAtEachWidth(page, widths)).toEqual({});
		});
	});
}
