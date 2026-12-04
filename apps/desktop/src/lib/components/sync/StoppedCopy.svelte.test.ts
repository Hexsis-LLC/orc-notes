// A copy of another machine that stopped, said plainly by the kind of stop
// (issue #114, review of PR #129).
import { render, screen } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import StoppedCopy from './StoppedCopy.svelte';

function show(cause?: 'unreadable' | 'holds_differed' | 'other', live = false) {
	render(StoppedCopy, { name: 'MacBook Pro', seq: 12, why: 'the reason itself', cause, live });
}

describe('Given a copy stopped at an operation this version cannot read', () => {
	it('Then it says updating Orc Notes usually fixes it', () => {
		show('unreadable');
		expect(
			screen.getByText(
				"MacBook Pro's copy stopped at the service's operation 12: this version of Orc Notes can't read it. Updating Orc Notes usually fixes it."
			)
		).toBeTruthy();
	});
});

describe('Given a copy an earlier version stopped over its recorded holds', () => {
	it('Then it says it starts again on its own', () => {
		show('holds_differed');
		expect(
			screen.getByText(
				"MacBook Pro's copy stopped at the service's operation 12: an earlier version of Orc Notes couldn't apply it. It starts again on its own."
			)
		).toBeTruthy();
	});
});

describe('Given a copy stopped for another reason', () => {
	it('Then it says so neutrally, pointing at the details', () => {
		show('other');
		expect(
			screen.getByText(
				"MacBook Pro's copy stopped at the service's operation 12: this copy couldn't apply it. The details say why."
			)
		).toBeTruthy();
	});
});

describe('Given a stop from before its kind was recorded', () => {
	it('Then it says so neutrally', () => {
		show(undefined);
		expect(screen.getByText(/this copy couldn't apply it\. The details say why\./)).toBeTruthy();
	});
});

describe('Given a stop shown as a live region', () => {
	it('Then only its plain line is announced, not its details', () => {
		show('other', true);
		expect(screen.getByRole('status').textContent?.includes('Details')).toBe(false);
	});
});
