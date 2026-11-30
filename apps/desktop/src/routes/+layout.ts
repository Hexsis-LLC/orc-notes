// A single-page app inside Tauri's webview: nothing renders on a server and
// nothing is prerendered (FR-001).
export const ssr = false;
export const prerender = false;

export async function load() {
	// In `pnpm dev` outside Tauri, show invented sample data (never in a build).
	if (import.meta.env.DEV && !('__TAURI_INTERNALS__' in window)) {
		const { installFixtures } = await import('$lib/api/fixtures/index');
		installFixtures();
		const theme = new URL(location.href).searchParams.get('theme');
		if (theme === 'light') document.documentElement.dataset.theme = 'light';
	}
	return {};
}
