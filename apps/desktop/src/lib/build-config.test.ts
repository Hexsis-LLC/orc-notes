// @vitest-environment node
// The front end builds the same bytes from one commit, so the .deb and the
// .rpm do too (release-deb-rpm FR-002, AC-004): SvelteKit's version, which
// lands in every chunk, is a fixed name rather than the build's time.
import { describe, expect, it } from 'vitest';
import config from '../../svelte.config.js';

describe('Given the SvelteKit config', () => {
	it('Then its version is a fixed name, not the build time', () => {
		expect(config.kit?.version?.name).toBe('orc-notes');
	});
});
