// Settings at a phone's width and a wide screen's (desktop-layout-linux
// FR-017 to FR-020, AC-005): labels above values when narrow, the Linux
// update commands on unbroken lines that scroll inside their block, and one
// scroll bar at the window's edge.
import { expect, test, type Page } from '@playwright/test';
import { openView } from './support/open';

test.describe('Given Settings on Linux at 360 px', () => {
	test.beforeEach(async ({ page }) => openView(page, '/about', 'linux', 360));

	test('Then each label sits above its value', async ({ page }) => {
		const label = await page.getByText('Desktop app', { exact: true }).boundingBox();
		const value = await page
			.getByText('Desktop app', { exact: true })
			.locator('xpath=..')
			.locator('.value')
			.boundingBox();

		expect(value!.y).toBeGreaterThanOrEqual(label!.y + label!.height);
	});

	test("Then a row's label keeps one line, with its two buttons under the value", async ({
		page
	}) => {
		const label = await page.getByText('Claude Code skill', { exact: true }).boundingBox();
		const update = await page.getByRole('button', { name: /^Update to/ }).boundingBox();

		expect([label!.height, update!.y > label!.y + label!.height]).toEqual([20, true]);
	});

	test('Then every update command is one unbroken line', async ({ page }) => {
		const block = page.getByLabel('Commands that update Orc Notes').locator('pre');
		const { lines, commands } = await block.evaluate((pre) => {
			const style = getComputedStyle(pre);
			const padding = parseFloat(style.paddingTop) + parseFloat(style.paddingBottom);
			return {
				lines: Math.round((pre.clientHeight - padding) / parseFloat(style.lineHeight)),
				commands: (pre.textContent ?? '').split('\n').length
			};
		});

		expect(lines).toBe(commands);
	});

	test('Then the block scrolls sideways inside itself', async ({ page }) => {
		const scrolls = await page
			.getByLabel('Commands that update Orc Notes')
			.locator('pre')
			.evaluate(
				(pre) => pre.scrollWidth > pre.clientWidth && getComputedStyle(pre).overflowX === 'auto'
			);

		expect(scrolls).toBe(true);
	});
});

// harness-agent-skills AC-012: Windows' long paths, which have no spaces.
test.describe('Given Settings on Windows at 360 px', () => {
	test.beforeEach(async ({ page }) => openView(page, '/about', 'windows', 360));

	test("When the shared skill's removal is asked for, then its path stays inside the question", async ({
		page
	}) => {
		const row = page.getByText('Codex, Antigravity, and Grok Build skill', { exact: true });
		await row.locator('xpath=..').getByRole('button', { name: 'Remove…' }).click();
		const dialog = page.getByRole('dialog');
		await dialog.getByText('C:\\Users\\sam\\.agents\\skills\\orcnotes\\SKILL.md').waitFor();

		expect(await dialog.evaluate((box) => box.scrollWidth - box.clientWidth)).toBe(0);
	});
});

test.describe('Given Settings on Linux at 1512 px', () => {
	test.beforeEach(async ({ page }) => openView(page, '/about', 'linux', 1512));

	test('Then every update command shows whole, with nothing to scroll', async ({ page }) => {
		const hidden = await page
			.getByLabel('Commands that update Orc Notes')
			.locator('pre')
			.evaluate((pre) => pre.scrollWidth - pre.clientWidth);

		expect(hidden).toBe(0);
	});
});

test.describe('Given Settings on macOS at 1512 px', () => {
	test.beforeEach(async ({ page }) => openView(page, '/about', 'macos', 1512));

	test("Then the box that scrolls reaches the window's right edge", async ({ page }) => {
		expect(await scrollBoxRight(page)).toBe(1512);
	});
});

/** The right edge of the box Settings scrolls in. */
async function scrollBoxRight(page: Page): Promise<number> {
	return page.getByRole('heading', { name: 'Settings', level: 1 }).evaluate((heading) => {
		let box: HTMLElement | null = heading.parentElement;
		while (box && !['auto', 'scroll'].includes(getComputedStyle(box).overflowY))
			box = box.parentElement;
		return box ? Math.round(box.getBoundingClientRect().right) : 0;
	});
}
