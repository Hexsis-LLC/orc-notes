import { cleanup, render, screen } from '@testing-library/svelte';
import { afterEach, describe, expect, it } from 'vitest';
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
