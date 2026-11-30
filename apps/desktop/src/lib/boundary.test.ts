// @vitest-environment node
// The front end's own boundary, as ESLint enforces it (NFR-001, NFR-003,
// AC-026): code planted under src/ that opens a network connection or renders
// raw HTML fails the project's lint.
import { ESLint } from 'eslint';
import { beforeAll, describe, expect, it } from 'vitest';

let eslint: ESLint;

beforeAll(() => {
	// ESLint finds the project's config from the working directory, apps/desktop.
	eslint = new ESLint({
		// A planted file isn't in tsconfig, so it's linted without type
		// information; the boundary's rules need none.
		overrideConfig: {
			files: ['**/*.svelte'],
			languageOptions: { parserOptions: { projectService: false } }
		}
	});
});

async function errorsIn(code: string, filePath: string): Promise<string[]> {
	const [result] = await eslint.lintText(code, { filePath });
	return result.messages.filter((m) => m.severity === 2).map((m) => m.ruleId ?? m.message);
}

describe.each([
	['a fetch call', "export const load = () => fetch('https://example.com');"],
	['a WebSocket', "export const open = () => new WebSocket('wss://example.com');"],
	['an XMLHttpRequest', 'export const open = () => new XMLHttpRequest();'],
	['an EventSource', "export const open = () => new EventSource('https://example.com');"],
	['window.fetch', "export const load = () => window.fetch('https://example.com');"]
])('Given %s planted in the front end', (_, code) => {
	describe('When ESLint lints it', () => {
		let errors: string[];

		beforeAll(async () => {
			errors = await errorsIn(code, 'src/lib/planted.js');
		});

		it('Then it fails as a network connection', () => {
			expect(errors.some((rule) => rule.startsWith('no-restricted-'))).toBe(true);
		});
	});
});

describe('Given {@html} planted in a component', () => {
	describe('When ESLint lints it', () => {
		let errors: string[];

		beforeAll(async () => {
			errors = await errorsIn(
				'<script>\n\tlet { body } = $props();\n</script>\n\n{@html body}\n',
				'src/lib/Planted.svelte'
			);
		});

		it('Then it fails as raw HTML', () => {
			expect(errors).toContain('svelte/no-at-html-tags');
		});
	});
});
