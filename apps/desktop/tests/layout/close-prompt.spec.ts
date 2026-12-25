// The close prompt and Settings › General's close row (close-to-menu-bar
// NFR-002, NFR-003, AC-006): at every width from 360 px the prompt stays in
// the window without scrolling sideways, keeps focus inside it, and closes
// on Escape; and the row, with Linux's no-tray note, never scrolls the page,
// sticks out, or overlaps.
import { expect, test, type Page } from '@playwright/test';
import { problemsAtEachWidth } from './support/checks';
import { height, openView, platforms, settle, widths } from './support/open';

test.use({ reducedMotion: 'reduce' });

// Closing quits on Windows, so the prompt never shows there (windows-release
// FR-009).
for (const platform of platforms.filter((it) => it !== 'windows')) {
	test.describe(`Given the list on ${platform} with closing set to ask`, () => {
		test.beforeEach(async ({ page }) => openView(page, '/', platform, 360));

		test('When the window is closed and resized from 360 to 1512 px, then at no width does the prompt stick out or scroll sideways', async ({
			page
		}) => {
			await requestClose(page);

			expect(await promptProblems(page)).toEqual({});
		});

		test('When the window is closed and Tab is pressed through the prompt twice over, then focus never leaves it', async ({
			page
		}) => {
			await requestClose(page);
			const outside: string[] = [];
			for (let press = 0; press < 8; press += 1) {
				await page.keyboard.press('Tab');
				const where = await page.evaluate(() => {
					const focused = document.activeElement;
					if (!focused || focused === document.body || focused.closest('dialog')) return null;
					return focused.outerHTML.slice(0, 80);
				});
				if (where) outside.push(where);
			}

			expect(outside).toEqual([]);
		});

		test('When the window is closed and Escape is pressed, then the prompt closes', async ({
			page
		}) => {
			await requestClose(page);
			await page.keyboard.press('Escape');
			await settle(page);

			expect(await page.getByRole('dialog').count()).toBe(0);
		});
	});
}

test.describe('Given Settings on Linux with no bar showing the tray icon', () => {
	test.beforeEach(async ({ page }) => openView(page, '/about', 'linux', 360, { tray: 'none' }));

	test('When the window is resized from 360 to 1512 px, then at no width does the close row scroll the page, stick out, or overlap', async ({
		page
	}) => {
		await page.getByText('No bar is showing the tray icon').scrollIntoViewIfNeeded();

		expect(await problemsAtEachWidth(page, widths)).toEqual({});
	});
});

/** Closes the window, as the backend asks when closing is set to ask. */
async function requestClose(page: Page) {
	await page.evaluate(() =>
		(
			window as unknown as { __fixtures: { requestClose(): Promise<void> } }
		).__fixtures.requestClose()
	);
	await page.getByRole('dialog', { name: 'Keep Orc Notes running?' }).waitFor();
	await settle(page);
}

/**
 * What breaks in the open prompt at each width: it leaves the window, or it
 * scrolls sideways. A modal sits in the top layer, over the page and outside
 * its boxes, so the page's own checks don't apply to it.
 */
async function promptProblems(page: Page): Promise<Record<number, string[]>> {
	const found: Record<number, string[]> = {};
	for (const width of widths) {
		await page.setViewportSize({ width, height });
		await settle(page);
		const problems = await page.evaluate(() => {
			const out: string[] = [];
			const dialog = document.querySelector('dialog[open]')!;
			const box = dialog.getBoundingClientRect();
			if (box.left < 0 || box.right > window.innerWidth + 1)
				out.push(`the prompt leaves the window sideways (${box.left}–${box.right})`);
			if (box.top < 0 || box.bottom > window.innerHeight + 1)
				out.push(`the prompt leaves the window (${box.top}–${box.bottom})`);
			if (dialog.scrollWidth > dialog.clientWidth + 1) out.push('the prompt scrolls sideways');
			for (const button of dialog.querySelectorAll('.buttons button')) {
				const b = button.getBoundingClientRect();
				if (b.right > box.right + 1) out.push(`"${button.textContent?.trim()}" sticks out`);
			}
			return out;
		});
		if (problems.length > 0) found[width] = problems;
	}
	return found;
}
