import { render, screen } from '@testing-library/svelte';
import { describe, expect, it, vi } from 'vitest';
import Sidebar from './Sidebar.svelte';

vi.mock('$app/state', () => ({ page: { url: new URL('http://app/') } }));

const waitingLink = () => screen.getByRole('link', { name: /Waiting on you/ });

describe('Given three entries waiting on you', () => {
	it('When the sidebar shows, then Waiting on you carries the count', () => {
		render(Sidebar, { props: { waitingCount: 3 } });
		expect(waitingLink().textContent?.replace(/\s+/g, ' ').trim()).toBe(
			'Waiting on you 3 waiting on you'
		);
	});
});

describe("Given Waiting on you couldn't be read", () => {
	it('When the sidebar shows, then Waiting on you says so instead of showing no count', () => {
		render(Sidebar, { props: { waitingError: 'The database is busy.' } });
		const mark = waitingLink().querySelector('.unknown') as HTMLElement;
		expect([mark.textContent?.replace(/\s+/g, ' ').trim(), mark.title]).toEqual([
			"? couldn't read what's waiting on you",
			"Couldn't read what's waiting on you: The database is busy."
		]);
	});
});

describe('Given work held from another machine', () => {
	it('When the sidebar shows, then it links Other machines', () => {
		render(Sidebar, { otherMachines: 1 });

		expect(screen.getByRole('link', { name: /Other machines/ })).toBeTruthy();
	});
});

describe('Given no work from another machine', () => {
	it('When the sidebar shows, then it has no Other machines link', () => {
		render(Sidebar, { otherMachines: 0 });

		expect(screen.queryByRole('link', { name: /Other machines/ })).toBeNull();
	});
});
