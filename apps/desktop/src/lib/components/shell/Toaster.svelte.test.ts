// The toasts (FR-042): shown in the corner, announced, at most two, gone
// after two seconds unless the pointer rests on them, errors staying.
import { fireEvent, render, screen } from '@testing-library/svelte';
import { flushSync } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { announcements } from '$lib/nav/announce.svelte';
import { TOAST_FOR, toasts } from '$lib/nav/toasts.svelte';
import Toaster from './Toaster.svelte';

const shown = () => [...document.querySelectorAll('.toast .text')].map((t) => t.textContent);

beforeEach(() => {
	vi.useFakeTimers();
	render(Toaster);
});

afterEach(() => {
	toasts.clear();
	vi.useRealTimers();
	Reflect.deleteProperty(window, 'matchMedia');
});

/** Shows a toast and lets the announcement land. */
async function show(text: string, tone: 'info' | 'error' = 'info') {
	toasts.show(text, { tone });
	await vi.advanceTimersByTimeAsync(0);
	flushSync();
}

describe('Given an action with nothing else on screen to show for it', () => {
	describe('When it says "Link copied"', () => {
		beforeEach(() => show('Link copied'));

		it('Then the toast shows it', () => {
			expect(shown()).toEqual(['Link copied']);
		});

		it('Then the polite live region announces it', () => {
			expect(announcements.message).toBe('Link copied');
		});
	});

	describe('When two seconds pass', () => {
		beforeEach(async () => {
			await show('Link copied');
			await vi.advanceTimersByTimeAsync(TOAST_FOR);
			flushSync();
		});

		it('Then it has gone', () => {
			expect(shown()).toEqual([]);
		});
	});

	describe('When the pointer rests on it for longer than two seconds', () => {
		beforeEach(async () => {
			await show('Link copied');
			await fireEvent.pointerEnter(document.querySelector('.toaster')!);
			await vi.advanceTimersByTimeAsync(TOAST_FOR * 2);
			flushSync();
		});

		it('Then it stays', () => {
			expect(shown()).toEqual(['Link copied']);
		});
	});

	describe('When it is dismissed', () => {
		beforeEach(async () => {
			await show('Link copied');
			await fireEvent.click(screen.getByRole('button', { name: 'Dismiss: Link copied' }));
			flushSync();
		});

		it('Then it has gone', () => {
			expect(shown()).toEqual([]);
		});
	});
});

describe('Given the pointer resting on the only toast', () => {
	describe('When that toast is dismissed and another shows, and two seconds pass', () => {
		beforeEach(async () => {
			await show('Link copied');
			await fireEvent.pointerEnter(document.querySelector('.toaster')!);
			await fireEvent.click(screen.getByRole('button', { name: 'Dismiss: Link copied' }));
			flushSync();
			await show('Up to date');
			await vi.advanceTimersByTimeAsync(TOAST_FOR);
			flushSync();
		});

		it('Then the new toast has gone by itself', () => {
			expect(shown()).toEqual([]);
		});
	});
});

describe('Given three actions in a row', () => {
	beforeEach(async () => {
		await show('Link copied');
		await show('Up to date');
		await show('Update checks turned off');
	});

	it('When the third shows, then it replaces the oldest, leaving two', () => {
		expect(shown()).toEqual(['Up to date', 'Update checks turned off']);
	});
});

describe('Given a failed action', () => {
	beforeEach(async () => {
		await show("Couldn't copy the link: the clipboard is unavailable", 'error');
		await vi.advanceTimersByTimeAsync(TOAST_FOR * 3);
		flushSync();
	});

	it('When it has shown for longer than two seconds, then it stays in the error style', () => {
		expect([shown(), document.querySelector('.toast')?.getAttribute('data-toast')]).toEqual([
			["Couldn't copy the link: the clipboard is unavailable"],
			'error'
		]);
	});
});

describe('Given reduced motion', () => {
	beforeEach(async () => {
		window.matchMedia = ((query: string) => ({
			matches: query.includes('reduce'),
			media: query
		})) as unknown as typeof window.matchMedia;
		await show('Up to date');
	});

	it('When a toast shows, then it is there at once and readable', () => {
		expect(shown()).toEqual(['Up to date']);
	});

	it('When two seconds pass, then it goes at once', async () => {
		await vi.advanceTimersByTimeAsync(TOAST_FOR);
		flushSync();

		expect(shown()).toEqual([]);
	});
});

describe('Given a toast that offers an action', () => {
	const ran: string[] = [];

	beforeEach(async () => {
		toasts.show('That was an old OR Notes link. Links now start orcnotes://.', {
			action: { label: 'Copy new link', run: () => void ran.push('copied') }
		});
		await vi.advanceTimersByTimeAsync(0);
		flushSync();
	});

	afterEach(() => {
		ran.length = 0;
	});

	describe('When its action is chosen', () => {
		beforeEach(async () => {
			await fireEvent.click(screen.getByRole('button', { name: 'Copy new link' }));
		});

		it('Then the action runs', () => {
			expect(ran).toEqual(['copied']);
		});
	});

	// Review round 3 of #139: used is done.
	describe('When its action is chosen', () => {
		beforeEach(async () => {
			await fireEvent.click(screen.getByRole('button', { name: 'Copy new link' }));
			flushSync();
		});

		it('Then the toast goes', () => {
			expect(shown()).toEqual([]);
		});
	});

	describe('When its time passes', () => {
		beforeEach(async () => {
			await vi.advanceTimersByTimeAsync(TOAST_FOR * 2);
			flushSync();
		});

		it('Then it stays, so the action can still be chosen', () => {
			expect(shown()).toEqual(['That was an old OR Notes link. Links now start orcnotes://.']);
		});
	});
});

// A screen reader hears that a toast has an action and can reach it from
// the landmarks (review A).
describe('Given the toaster', () => {
	describe('When a toast that offers an action shows', () => {
		beforeEach(async () => {
			toasts.show('Links now start orcnotes://.', {
				action: { label: 'Copy new link', run: () => {} }
			});
			await vi.advanceTimersByTimeAsync(0);
			flushSync();
		});

		it('Then the polite live region says its action is in the notifications', () => {
			expect(announcements.message).toBe(
				'Links now start orcnotes://. Copy new link is in the notifications'
			);
		});

		it('Then the toasts are a landmark named Notifications', () => {
			expect(screen.getByRole('region', { name: 'Notifications' })).toBeTruthy();
		});
	});
});

/** Shows a toast with one action labelled `label`. */
async function showWithAction(text: string, label: string) {
	toasts.show(text, { action: { label, run: () => {} } });
	await vi.advanceTimersByTimeAsync(0);
	flushSync();
}

// Review round 3 of #139: toasts with actions never pile up.
describe('Given a toast with an action showing', () => {
	beforeEach(() => showWithAction('Omarchy has one too.', "Open Omarchy's"));

	describe('When the same toast shows again', () => {
		beforeEach(() => showWithAction('Omarchy has one too.', "Open Omarchy's"));

		it('Then one shows', () => {
			expect(shown()).toEqual(['Omarchy has one too.']);
		});
	});

	describe('When two other toasts with actions show', () => {
		beforeEach(async () => {
			await showWithAction('The Pi has one too.', "Open the Pi's");
			await showWithAction('That was an old OR Notes link.', 'Copy new link');
		});

		it('Then the oldest has gone, leaving two', () => {
			expect(shown()).toEqual(['The Pi has one too.', 'That was an old OR Notes link.']);
		});
	});
});
