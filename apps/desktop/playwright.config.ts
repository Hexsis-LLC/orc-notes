import { defineConfig, devices } from '@playwright/test';

// The layout tests (docs/development/desktop-app.md): every view in headless
// Chromium over the dev fixtures, at widths from a phone's to a wide screen's.
// The dev server gets a port of its own, so it never clashes with the 5173
// that `task app:dev` and Tauri's window use.
const port = 5174;

// LAYOUT_WEBKIT=1 runs the suite in WebKit too, by hand on a Mac. Playwright's
// WebKit build doesn't run on Arch, so `task check` runs Chromium only.
const webkit = process.env.LAYOUT_WEBKIT === '1';

export default defineConfig({
	testDir: 'tests/layout',
	fullyParallel: true,
	forbidOnly: Boolean(process.env.CI),
	retries: 0,
	reporter: 'list',
	use: {
		baseURL: `http://localhost:${port}`,
		// The app's own surfaces, without the system's dark mode or scaling.
		colorScheme: 'light',
		deviceScaleFactor: 1
	},
	projects: [
		{ name: 'chromium', use: { ...devices['Desktop Chrome'], deviceScaleFactor: 1 } },
		...(webkit
			? [{ name: 'webkit', use: { ...devices['Desktop Safari'], deviceScaleFactor: 1 } }]
			: [])
	],
	webServer: {
		command: `pnpm exec vite dev --port ${port} --strictPort`,
		url: `http://localhost:${port}`,
		reuseExistingServer: false,
		timeout: 60_000
	}
});
