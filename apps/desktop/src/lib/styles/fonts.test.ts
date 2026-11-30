import { describe, expect, it } from 'vitest';

// The app makes no network connection (NFR-001), so every font is bundled
// (NFR-012) and no stylesheet names a remote origin.
const styleSources = import.meta.glob('/src/**/*.{css,svelte}', {
	query: '?raw',
	import: 'default',
	eager: true
}) as Record<string, string>;
const bundledFonts = Object.keys(import.meta.glob('/static/fonts/*.woff2'));

function fontFaceSources(): string[] {
	const urls: string[] = [];
	for (const css of Object.values(styleSources)) {
		for (const face of css.matchAll(/@font-face\s*{[^}]*}/g)) {
			for (const url of face[0].matchAll(/url\(\s*['"]?([^'")]+)['"]?\s*\)/g)) urls.push(url[1]);
		}
	}
	return urls;
}

describe('Given the front end stylesheets', () => {
	it('Then they declare at least one font face', () => {
		expect(fontFaceSources().length).toBeGreaterThan(0);
	});

	it('Then every font face loads a file bundled in static/fonts', () => {
		const missing = fontFaceSources().filter((url) => !bundledFonts.includes(`/static${url}`));

		expect(missing).toEqual([]);
	});

	it('Then no stylesheet names a remote origin', () => {
		const remote = Object.entries(styleSources)
			.filter(([, css]) => /url\(\s*['"]?(https?:)?\/\/|@import\s+['"]?(https?:)?\/\//.test(css))
			.map(([path]) => path);

		expect(remote).toEqual([]);
	});
});
