// The workspace header as it narrows (desktop-layout-linux FR-013): tabs with
// icons, then tabs with words alone, then one View menu, with the sessions
// menu whole beside them. Its tabs also stay on the machine whose workspace is
// open (sync-service FR-030), through the app's own routes.
import { expect, test } from '@playwright/test';
import { openView } from './support/open';

test.describe("Given a session's Log tab on Linux", () => {
	test('When the window is 1512 px wide, then the tabs show with their icons', async ({ page }) => {
		await openView(page, '/w/orc-notes/session/orchestrator/log', 'linux', 1512);

		await expect(
			page.getByRole('navigation', { name: 'Views' }).locator('svg').first()
		).toBeVisible();
	});

	test('When the window is 640 px wide, then the tabs show as words alone', async ({ page }) => {
		await openView(page, '/w/orc-notes/session/orchestrator/log', 'linux', 640);

		await expect(
			page.getByRole('navigation', { name: 'Views' }).locator('svg').first()
		).toBeHidden();
	});

	test('When the window is 360 px wide, then one View menu names the current tab', async ({
		page
	}) => {
		await openView(page, '/w/orc-notes/session/orchestrator/log', 'linux', 360);

		await expect(page.getByRole('button', { name: 'View: Log' })).toBeVisible();
	});

	test('When the window is 360 px wide, then the sessions menu shows whole', async ({ page }) => {
		await openView(page, '/w/orc-notes/session/orchestrator/log', 'linux', 360);
		const menu = await page.getByRole('button', { name: /orchestrator/ }).boundingBox();

		expect(menu!.x + menu!.width).toBeLessThanOrEqual(360 - 16);
	});
});

test.describe("Given the List of Omarchy's orc-notes, while this machine has its own", () => {
	const onOmarchy = '/m/0193a1b2-0000-7000-8000-00000000000b/w/orc-notes';

	test.beforeEach(async ({ page }) => openView(page, `${onOmarchy}/list`, 'macos', 1280));

	test.describe('When its Kanban tab is clicked', () => {
		test.beforeEach(async ({ page }) => {
			const kanban = page
				.getByRole('navigation', { name: 'Views' })
				.getByRole('link', { name: 'Kanban' });
			await kanban.click();
			await expect(kanban).toHaveAttribute('aria-current', 'page');
		});

		test("Then the route is Omarchy's Kanban", ({ page }) => {
			expect(new URL(page.url()).pathname).toBe(`${onOmarchy}/kanban`);
		});

		test("Then the workspace shown is Omarchy's, read-only", async ({ page }) => {
			await expect(
				page.getByRole('note', { name: "Omarchy's workspace, read-only" })
			).toBeVisible();
		});
	});
});
