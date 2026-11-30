import { describe, expect, it } from 'vitest';
import tokensCss from './tokens.css?raw';

// WCAG 2.2 AA (NFR-006): every text colour the design sets on a surface
// reaches 4.5:1 in both themes. These are the pairs the design uses; a new
// colour pairing joins this list in the same change.
const pairs: [string, string][] = [
	...['--text', '--text-2', '--text-3'].flatMap((fg) =>
		['--bg', '--side', '--canvas', '--raise', '--hover', '--sel', '--accent-soft'].map(
			(bg): [string, string] => [fg, bg]
		)
	),
	['--accent', '--bg'],
	['--accent', '--side'],
	['--accent', '--raise'],
	['--accent', '--accent-soft'],
	['--accent-ink', '--accent']
];

type Rgba = [number, number, number, number];

function parseColour(value: string): Rgba {
	const hex = value.match(/^#([0-9a-f]{6})$/i);
	if (hex) {
		const n = parseInt(hex[1], 16);
		return [(n >> 16) & 255, (n >> 8) & 255, n & 255, 1];
	}
	const rgba = value.match(/^rgba\(\s*(\d+),\s*(\d+),\s*(\d+),\s*([\d.]+)\s*\)$/);
	if (rgba) return [Number(rgba[1]), Number(rgba[2]), Number(rgba[3]), Number(rgba[4])];
	throw new Error(`unsupported colour ${value}`);
}

function over([r, g, b, a]: Rgba, [br, bg, bb]: Rgba): Rgba {
	return [r * a + br * (1 - a), g * a + bg * (1 - a), b * a + bb * (1 - a), 1];
}

function luminance([r, g, b]: Rgba): number {
	const channel = (c: number) => {
		const s = c / 255;
		return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
	};
	return 0.2126 * channel(r) + 0.7152 * channel(g) + 0.0722 * channel(b);
}

function contrast(fg: Rgba, bg: Rgba): number {
	const [hi, lo] = [luminance(fg), luminance(bg)].sort((x, y) => y - x);
	return (hi + 0.05) / (lo + 0.05);
}

function declarations(block: string): Map<string, string> {
	const found = new Map<string, string>();
	for (const match of block.matchAll(/(--[\w-]+):\s*([^;]+);/g))
		found.set(match[1], match[2].trim());
	return found;
}

function themes(): Record<'light' | 'dark', Map<string, string>> {
	const darkStart = tokensCss.indexOf('@media (prefers-color-scheme: dark)');
	const light = declarations(tokensCss.slice(0, darkStart));
	const dark = new Map([...light, ...declarations(tokensCss.slice(darkStart))]);
	return { light, dark };
}

function resolve(theme: Map<string, string>, name: string): Rgba {
	const value = theme.get(name);
	if (!value) throw new Error(`${name} isn't declared`);
	const colour = parseColour(value);
	// A translucent surface sits on the page background.
	return colour[3] < 1 ? over(colour, parseColour(theme.get('--bg')!)) : colour;
}

describe('Given the design tokens', () => {
	for (const [name, theme] of Object.entries(themes())) {
		describe(`When the ${name} theme is read`, () => {
			for (const [fg, bg] of pairs) {
				it(`Then ${fg} on ${bg} reaches 4.5:1`, () => {
					const surface = resolve(theme, bg);
					const ink = over(parseColour(theme.get(fg)!), surface);

					expect(contrast(ink, surface)).toBeGreaterThanOrEqual(4.5);
				});
			}
		});
	}
});
