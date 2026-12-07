import { cleanup, render, screen } from '@testing-library/svelte';
import { afterEach, describe, expect, it } from 'vitest';
import { flushSync } from 'svelte';
import { announcements } from '$lib/nav/announce.svelte';
import ReadOnlyBar from './ReadOnlyBar.svelte';

const mac = { id: 'id-mac', name: 'mac' };

describe("Given another machine's workspace whose copy is current", () => {
	afterEach(() => cleanup());

	it('Then the bar names the machine where changes happen', () => {
		render(ReadOnlyBar, {
			held: { machine: mac, as_of: new Date().toISOString(), stopped: null }
		});
		expect(screen.getByRole('note').textContent).toContain('Changes happen on mac.');
	});

	it('Then the bar says it is read-only', () => {
		render(ReadOnlyBar, {
			held: { machine: mac, as_of: new Date().toISOString(), stopped: null }
		});
		expect(screen.getByText('Read-only')).toBeTruthy();
	});
});

describe('Given a copy that was never updated', () => {
	afterEach(() => cleanup());

	it('Then the bar says so', () => {
		render(ReadOnlyBar, { held: { machine: mac, as_of: null, stopped: null } });
		expect(screen.getByRole('note').textContent).toContain('Copy not updated yet.');
	});
});

describe('Given a copy that stopped', () => {
	afterEach(() => cleanup());

	it('Then the bar says why', () => {
		render(ReadOnlyBar, {
			held: {
				machine: mac,
				as_of: null,
				stopped: { machine: 'id-mac', seq: 12, why: 'mac sent work this version can’t read' }
			}
		});
		expect(screen.getByRole('note').textContent).toContain(
			'This copy stopped: mac sent work this version can’t read'
		);
	});
});

// A note isn't announced as the route changes, so arriving says it
// (review round 1 of #139, L7).
describe("Given another machine's workspace opening", () => {
	afterEach(() => cleanup());

	it('Then arriving announces that it is read-only on that machine', async () => {
		render(ReadOnlyBar, { held: { machine: mac, as_of: null, stopped: null } });
		flushSync();
		await Promise.resolve();

		expect(announcements.message).toBe('Read-only on mac');
	});
});

describe('Given the bar showing, when its copy refreshes with the same machine', () => {
	afterEach(() => cleanup());

	it('Then nothing is announced again', async () => {
		const bar = render(ReadOnlyBar, { held: { machine: mac, as_of: null, stopped: null } });
		flushSync();
		await Promise.resolve();
		announcements.message = '';

		await bar.rerender({
			held: { machine: { ...mac }, as_of: new Date().toISOString(), stopped: null }
		});
		flushSync();
		await Promise.resolve();

		expect(announcements.message).toBe('');
	});
});
