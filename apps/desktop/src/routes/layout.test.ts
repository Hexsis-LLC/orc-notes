import { describe, expect, it } from 'vitest';
import * as layout from './+layout';

// The app runs as a single-page app inside Tauri's webview (FR-001).
describe('Given the root layout', () => {
	it('Then it renders nothing on a server', () => {
		expect(layout.ssr).toBe(false);
	});

	it('Then it prerenders nothing', () => {
		expect(layout.prerender).toBe(false);
	});
});
