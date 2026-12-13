// Every view at every width, on macOS and on Linux (desktop-layout-linux
// FR-028): nothing scrolls the whole page, sticks out, or overlaps.
import { expect, test } from '@playwright/test';
import { views } from '../../src/lib/testing/views';
import { problemsAtEachWidth } from './support/checks';
import { knownBroken } from './support/baseline';
import { openView, platforms, widths } from './support/open';

/** The database screens that stand in for every view (FR-016). */
const databaseScreens = ['missing', 'older', 'newer'];

for (const view of views) {
	for (const platform of platforms) {
		test.describe(`Given ${view.name} on ${platform}`, () => {
			test(`When the window is resized from ${widths[0]} to ${widths.at(-1)} px, then at no width does anything scroll the page, stick out, or overlap`, async ({
				page
			}) => {
				const broken = knownBroken(view.name, platform);
				test.fail(broken !== null, `known before ${broken}`);
				await openView(page, view.url, platform, widths[0]);

				expect(await problemsAtEachWidth(page, widths)).toEqual({});
			});
		});
	}
}

// Another machine's views open under /m/<id>/w/… through the reroute hook,
// and show its read-only bar, not a 404 (sync-service AC-026).
for (const view of views.filter((v) => v.machine)) {
	test.describe(`Given ${view.name}`, () => {
		test(`When it opens at ${view.url}, then the read-only bar names ${view.machine!.name}`, async ({
			page
		}) => {
			await openView(page, view.url, 'macos', 1200);

			await expect(
				page.getByRole('note', { name: `${view.machine!.name}'s workspace, read-only` })
			).toBeVisible();
		});
	});
}

for (const database of databaseScreens) {
	test.describe(`Given the ${database} database screen`, () => {
		test(`When the window is resized from ${widths[0]} to ${widths.at(-1)} px, then at no width does anything scroll the page, stick out, or overlap`, async ({
			page
		}) => {
			const broken = knownBroken(`the ${database} database screen`, 'macos');
			test.fail(broken !== null, `known before ${broken}`);
			await openView(page, '/', 'macos', widths[0], { database });

			expect(await problemsAtEachWidth(page, widths)).toEqual({});
		});
	});
}

// Add a project and Settings open on a fresh install, with no database
// (issue #214), and fit at every width there too, on each platform.
for (const [url, heading] of [
	['/add-project', 'Add a project'],
	['/about', 'Settings']
]) {
	for (const platform of platforms) {
		test.describe(`Given ${heading} with no database on ${platform}`, () => {
			test(`When it opens, then it shows ${heading}, not the database screen`, async ({ page }) => {
				await openView(page, url, platform, 1200, { database: 'missing' });

				await expect(page.getByRole('heading', { level: 1, name: heading })).toBeVisible();
			});

			test(`When the window is resized from ${widths[0]} to ${widths.at(-1)} px, then at no width does anything scroll the page, stick out, or overlap`, async ({
				page
			}) => {
				await openView(page, url, platform, widths[0], { database: 'missing' });

				expect(await problemsAtEachWidth(page, widths)).toEqual({});
			});
		});
	}
}
