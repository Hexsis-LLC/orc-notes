import { render, screen, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import type { Session } from '$lib/api';
import { setHarnesses } from '$lib/format/harness.svelte';
import SessionsMenu from './SessionsMenu.svelte';

const session = (
	name: string,
	state: 'open' | 'closed',
	extra: Partial<Session> = {}
): Session => ({
	name,
	harness: 'claude-code',
	state,
	created_at: '2026-11-28T00:00:00.000Z',
	last_activity_at: new Date(Date.now() - 5 * 60_000).toISOString(),
	closed_at: state === 'closed' ? '2026-11-28T10:00:00.000Z' : null,
	unfinished_count: 0,
	fog_count: 0,
	...extra
});

const panel = () => screen.getByRole('list');

describe('Given an open session and a closed one', () => {
	beforeEach(async () => {
		render(SessionsMenu, {
			sessions: [
				session('orchestrator', 'open', { harness: 't3-code', unfinished_count: 13, fog_count: 1 }),
				session('poc-build', 'closed')
			],
			filterHref: (name: string | null) =>
				name ? `/w/orc-notes/list?session=${name}` : '/w/orc-notes/list',
			logHref: (name: string) => `/w/orc-notes/session/${name}/log`,
			overviewHref: (name: string) => `/w/orc-notes/session/${name}/overview`
		});
		await userEvent.click(screen.getByRole('button', { name: /all sessions/i }));
	});

	describe('When the sessions are shown', () => {
		it('Then only the open session is listed', () => {
			expect(within(panel()).queryByText('poc-build')).toBeNull();
		});

		it('Then the open session shows its harness', () => {
			expect(within(panel()).getByText('T3 Code')).toBeTruthy();
		});

		it('Then the open session shows its last activity', () => {
			expect(within(panel()).getByText('5m ago')).toBeTruthy();
		});

		it('Then the open session shows its unfinished entries', () => {
			expect(within(panel()).getByText('13').parentElement?.textContent).toBe('13 unfinished');
		});

		it('Then the open session shows its open fog', () => {
			expect(within(panel()).getByText('1').parentElement?.textContent).toBe('1 fog');
		});

		it('Then selecting the session sets the session filter', () => {
			const link = within(panel()).getByText('orchestrator').closest('a');

			expect(link?.getAttribute('href')).toBe('/w/orc-notes/list?session=orchestrator');
		});

		it('Then the session offers its Overview tab', () => {
			expect(within(panel()).getByRole('link', { name: 'Overview' }).getAttribute('href')).toBe(
				'/w/orc-notes/session/orchestrator/overview'
			);
		});

		it('Then the session offers its Log tab', () => {
			expect(within(panel()).getByRole('link', { name: 'Log' }).getAttribute('href')).toBe(
				'/w/orc-notes/session/orchestrator/log'
			);
		});
	});

	describe('When the closed sessions are asked for', () => {
		beforeEach(() => userEvent.click(screen.getByRole('button', { name: 'Show 1 closed' })));

		it('Then the closed session is listed too', () => {
			expect(within(panel()).getByText('poc-build')).toBeTruthy();
		});
	});
});

describe('Given an open session in a registered harness', () => {
	beforeEach(async () => {
		setHarnesses([{ id: 'pi', name: 'Pi', built_in: false, machine: null }]);
		render(SessionsMenu, {
			sessions: [session('orchestrator', 'open', { harness: 'pi' })],
			filterHref: (name: string | null) =>
				name ? `/w/orc-notes/list?session=${name}` : '/w/orc-notes/list',
			logHref: (name: string) => `/w/orc-notes/session/${name}/log`,
			overviewHref: (name: string) => `/w/orc-notes/session/${name}/overview`
		});
		await userEvent.click(screen.getByRole('button', { name: /all sessions/i }));
	});

	afterEach(() => setHarnesses([]));

	it('When the sessions are shown, then the session shows its harness by its display name', () => {
		expect(within(panel()).getByText('Pi')).toBeTruthy();
	});
});
