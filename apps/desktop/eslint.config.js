import js from '@eslint/js';
import prettier from 'eslint-config-prettier';
import svelte from 'eslint-plugin-svelte';
import globals from 'globals';
import ts from 'typescript-eslint';
import svelteConfig from './svelte.config.js';

// The app makes no network connection (NFR-001): these are every browser API
// that can open one.
const networkApis = ['fetch', 'XMLHttpRequest', 'WebSocket', 'EventSource'];
const networkMessage =
	'Orc Notes makes no network connection (NFR-001); read data through the Tauri commands in src/lib/api.';

export default ts.config(
	{
		ignores: [
			'.svelte-kit/',
			'build/',
			'node_modules/',
			'src-tauri/',
			'test-results/',
			'playwright-report/'
		]
	},
	js.configs.recommended,
	...ts.configs.recommended,
	...svelte.configs.recommended,
	prettier,
	...svelte.configs.prettier,
	{
		languageOptions: { globals: { ...globals.browser, ...globals.node } }
	},
	{
		files: ['**/*.svelte', '**/*.svelte.ts', '**/*.svelte.js'],
		languageOptions: {
			parserOptions: {
				projectService: true,
				extraFileExtensions: ['.svelte'],
				parser: ts.parser,
				svelteConfig
			}
		}
	},
	{
		rules: {
			// Markdown renders from a syntax tree, never as raw HTML (NFR-003).
			'svelte/no-at-html-tags': 'error',
			'no-restricted-globals': [
				'error',
				...networkApis.map((name) => ({ name, message: networkMessage }))
			],
			'no-restricted-syntax': [
				'error',
				...networkApis.flatMap((name) => [
					{
						selector: `MemberExpression[property.name='${name}']`,
						message: networkMessage
					},
					{ selector: `NewExpression[callee.name='${name}']`, message: networkMessage }
				])
			]
		}
	}
);
