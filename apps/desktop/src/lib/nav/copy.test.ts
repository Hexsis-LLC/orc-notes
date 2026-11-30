import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { clearMocks, mockBackend } from '$lib/api/testing';
import { copyReference } from './copy';
import { toasts } from './toasts.svelte';

describe('Given a reference the core refuses to build', () => {
	beforeEach(async () => {
		mockBackend({
			build_reference: () => {
				throw { code: 'ENTRY_NOT_FOUND', message: 'No entry e99 in orc-notes.', details: null };
			}
		});
		await copyReference({ kind: 'entry', workspace: 'orc-notes', entry: 'e99' }).catch(() => {});
	});

	afterEach(() => {
		clearMocks();
		toasts.clear();
	});

	it('When it is copied, then an error toast gives the reason and stays', () => {
		expect(toasts.items.map((t) => [t.tone, t.text, t.sticky])).toEqual([
			['error', "Couldn't copy the link: No entry e99 in orc-notes.", true]
		]);
	});
});
