import { render, screen } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { resolve } from '$lib/nav/route';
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

describe('Given a newer release, 0.5.2, that the last check found', () => {
	beforeEach(() => {
		render(Sidebar, { update: '0.5.2' });
	});

	it('Then the sidebar offers the update to 0.5.2', () => {
		expect(screen.queryByRole('link', { name: 'Update to 0.5.2' })).not.toBeNull();
	});

	it('Then the offer comes right before Settings', () => {
		const offer = screen.getByRole('link', { name: 'Update to 0.5.2' });

		expect(offer.nextElementSibling).toBe(screen.getByRole('link', { name: /^Settings/ }));
	});

	it('Then the offer opens Settings, where the update installs', () => {
		const offer = screen.getByRole('link', { name: 'Update to 0.5.2' });

		expect(offer.getAttribute('href')).toBe(resolve('/about'));
	});
});

describe('Given no newer release to offer', () => {
	it('When the sidebar shows, then it offers no update', () => {
		render(Sidebar, { update: null });

		expect(screen.queryByRole('link', { name: /^Update to/ })).toBeNull();
	});
});
