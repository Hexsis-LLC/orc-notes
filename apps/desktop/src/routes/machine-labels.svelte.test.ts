// The sidebar names each workspace's machine while other machines' are
// listed too: this machine's orc-notes and Omarchy's are both identified
// (sync-service FR-030).
import { render, screen, within } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { installFixtures } from '$lib/api/fixtures/index';
import { clearMocks } from '$lib/api/testing';
import { settle } from '$lib/testing/entries';
import ViewHarness from './ViewHarness.svelte';
import Waiting from './waiting/+page.svelte';

vi.mock('$app/state', () => ({
	page: {
		params: {},
		url: new URL('http://app/waiting'),
		route: { id: '/waiting' },
		state: {}
	}
}));
vi.mock('$app/navigation', () => ({
	goto: vi.fn(),
	afterNavigate: vi.fn(),
	onNavigate: vi.fn(),
	beforeNavigate: vi.fn()
}));

describe("Given this machine's orc-notes and Omarchy's, in the sample data", () => {
	beforeEach(async () => {
		installFixtures();
		render(ViewHarness, { view: Waiting, inWorkspace: false });
		await settle();
	});

	afterEach(() => clearMocks());

	const rows = () =>
		within(screen.getByRole('navigation', { name: /workspaces/i }))
			.getAllByRole('link')
			.filter((link) => link.textContent?.includes('orc-notes'));

	describe('When the sidebar lists the workspaces', () => {
		it("Then this machine's row says This machine", () => {
			const own = rows().find((link) => link.getAttribute('href') === '/w/orc-notes')!;
			expect(own.textContent).toContain('This machine');
		});

		it("Then Omarchy's row names Omarchy", () => {
			const theirs = rows().find((link) => link.getAttribute('href')?.startsWith('/m/'))!;
			expect(theirs.textContent).toContain('Omarchy');
		});
	});
});
