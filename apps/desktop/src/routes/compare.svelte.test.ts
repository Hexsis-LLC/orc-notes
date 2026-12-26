import { render } from '@testing-library/svelte';
import { mockIPC } from '@tauri-apps/api/mocks';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { clearMocks } from '$lib/api/testing';
import { localDate } from '$lib/format/time';
import { settle } from '$lib/testing/entries';
import Page from './w/[workspace]/entry/[entry]/compare/[range]/+page.svelte';

vi.mock('$app/state', () => ({
	page: {
		params: { workspace: 'ws', entry: 'e12', range: '1..2' },
		url: new URL('http://app/w/ws/entry/e12/compare/1..2'),
		route: { id: '/w/[workspace]/entry/[entry]/compare/[range]' },
		state: {}
	}
}));
vi.mock('$app/navigation', () => ({ goto: vi.fn() }));

const said = () => document.querySelector('.entry-page')?.textContent;

/** Two versions of e12 are compared, and the core refuses with `refusal`. */
async function compare(refusal: { code: string; message: string; details?: object }) {
	mockIPC((command) => {
		if (command.startsWith('plugin:')) return null;
		throw refusal;
	});
	render(Page);
	await settle();
}

afterEach(() => clearMocks());

describe('Given an entry removed for good', () => {
	const at = '2026-01-03T20:00:00.000Z';

	it('When two of its versions are compared, then the page says only what happened to it', async () => {
		await compare({
			code: 'ENTRY_REMOVED',
			message: 'e12 was deleted on 3 January 2026 and has been removed for good',
			details: { entry: 'e12', deleted_at: at }
		});
		expect(said()).toBe(`e12 was deleted on ${localDate(at)} and has been removed for good.`);
	});
});

describe('Given an entry without a second version', () => {
	it("When two of its versions are compared, then the page says that they couldn't be", async () => {
		await compare({ code: 'VERSION_NOT_FOUND', message: 'e12 has no version 2' });
		expect(said()).toBe("Couldn't compare e12: e12 has no version 2");
	});
});
