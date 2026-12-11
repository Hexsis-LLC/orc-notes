// Settings › Workspaces and its delete dialog (workspace-delete FR-018,
// FR-019, AC-012), and Settings › Sync's refusal of a step that would drop
// an unsent delete with its Abandon dialog (FR-014): at every width from
// 360 px nothing scrolls the page, sticks out, or overlaps; and each dialog
// keeps focus inside it, closes on Escape, and gives focus back to the
// button that opened it (review of #184, L7).
import { expect, test, type Page } from '@playwright/test';
import { problemsAtEachWidth } from './support/checks';
import { height, openView, settle, widths } from './support/open';

test.use({ reducedMotion: 'reduce' });

/** Opens the first workspace's delete dialog in Settings. */
async function openDialog(page: Page) {
	await page
		.getByRole('button', { name: /^Delete .+…$/ })
		.first()
		.click();
	await page.getByRole('dialog').waitFor();
	await settle(page);
}

/**
 * What breaks in the open dialog at each width: it leaves the window, it
 * scrolls sideways, or a summary label overlaps its value. A modal sits in
 * the top layer, over the page and outside its boxes, so the page's own
 * checks don't apply to it.
 */
async function dialogProblems(page: Page): Promise<Record<number, string[]>> {
	const found: Record<number, string[]> = {};
	for (const width of widths) {
		await page.setViewportSize({ width, height });
		await settle(page);
		const problems = await page.evaluate(() => {
			const out: string[] = [];
			const dialog = document.querySelector('dialog[open]')!;
			const box = dialog.getBoundingClientRect();
			if (box.left < 0 || box.right > window.innerWidth + 1)
				out.push(`the dialog leaves the window sideways (${box.left}–${box.right})`);
			if (box.top < 0 || box.bottom > window.innerHeight + 1)
				out.push(`the dialog leaves the window (${box.top}–${box.bottom})`);
			if (dialog.scrollWidth > dialog.clientWidth + 1) out.push('the dialog scrolls sideways');
			for (const row of dialog.querySelectorAll('.summary li')) {
				const label = row.querySelector('.k')!.getBoundingClientRect();
				const value = row.querySelector('.v')!.getBoundingClientRect();
				if (label.right > value.left + 1)
					out.push(`"${row.querySelector('.k')!.textContent}" overlaps its value`);
			}
			return out;
		});
		if (problems.length > 0) found[width] = problems;
	}
	return found;
}

test.describe('Given Settings on macOS', () => {
	test.beforeEach(async ({ page }) => openView(page, '/about', 'macos', 360));

	test('When the window is resized from 360 to 1512 px, then at no width does anything scroll the page, stick out, or overlap', async ({
		page
	}) => {
		await page.getByRole('heading', { name: 'Workspaces', level: 2 }).scrollIntoViewIfNeeded();

		expect(await problemsAtEachWidth(page, widths)).toEqual({});
	});

	test("When a workspace's Delete… is pressed and the window is resized from 360 to 1512 px, then at no width does the dialog stick out or overlap", async ({
		page
	}) => {
		await openDialog(page);

		expect(await dialogProblems(page)).toEqual({});
	});

	test("When a workspace's Delete… is pressed and Tab is pressed through it twice over, then focus never leaves the dialog", async ({
		page
	}) => {
		await openDialog(page);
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

	test("When a workspace's Delete… is pressed and Escape is pressed, then the dialog closes", async ({
		page
	}) => {
		await openDialog(page);
		await page.keyboard.press('Escape');
		await settle(page);

		expect(await page.getByRole('dialog').count()).toBe(0);
	});

	test("When a workspace's Delete… is pressed and Escape is pressed, then focus is back on that Delete…", async ({
		page
	}) => {
		await openDialog(page);
		await page.keyboard.press('Escape');
		await settle(page);

		expect(await page.evaluate(() => document.activeElement?.textContent?.trim() ?? null)).toBe(
			'Delete…'
		);
	});
});

/**
 * Connects to another service, which the fixtures refuse with a delete
 * waiting unsent for the one this machine was on.
 */
async function refuseConnect(page: Page) {
	await page.getByRole('textbox', { name: 'Service address' }).fill('https://sync.example.com');
	await page.getByRole('textbox', { name: 'Connect token' }).fill('ocs_connect_layout');
	await page.getByRole('button', { name: /^Connect( and share)?$/ }).click();
	await page.locator('.unsent').waitFor();
	await settle(page);
}

/** Opens the refusal's Abandon dialog. */
async function openAbandon(page: Page) {
	await refuseConnect(page);
	await page.getByRole('button', { name: /^Abandon the deletes?…$/ }).click();
	await page.getByRole('dialog').waitFor();
	await settle(page);
}

test.describe('Given Settings on macOS with a delete waiting unsent', () => {
	test.beforeEach(async ({ page }) => openView(page, '/about', 'macos', 360, { sync: 'unsent' }));

	test('When Connect is refused and the window is resized from 360 to 1512 px, then at no width does anything scroll the page, stick out, or overlap', async ({
		page
	}) => {
		await refuseConnect(page);
		await page.locator('.unsent').scrollIntoViewIfNeeded();

		expect(await problemsAtEachWidth(page, widths)).toEqual({});
	});

	test('When Abandon the delete… is pressed and the window is resized from 360 to 1512 px, then at no width does the dialog stick out or overlap', async ({
		page
	}) => {
		await openAbandon(page);

		expect(await dialogProblems(page)).toEqual({});
	});

	test('When Abandon the delete… is pressed and Tab is pressed through it twice over, then focus never leaves the dialog', async ({
		page
	}) => {
		await openAbandon(page);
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

	test('When Abandon the delete… is pressed and Escape is pressed, then focus is back on Abandon the delete…', async ({
		page
	}) => {
		await openAbandon(page);
		await page.keyboard.press('Escape');
		await settle(page);

		expect(await page.getByRole('dialog').count()).toBe(0);
		expect(await page.evaluate(() => document.activeElement?.textContent?.trim() ?? null)).toBe(
			'Abandon the delete…'
		);
	});
});
