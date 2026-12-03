import { render, screen } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { emit } from '@tauri-apps/api/event';
import { flushSync } from 'svelte';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import type { SyncStatus } from '$lib/api';
import { clearMocks, mockBackend, type Backend } from '$lib/api/testing';
import { settle } from '$lib/testing/entries';
import SyncSettings from './SyncSettings.svelte';

const notConnected: SyncStatus = {
	connected: false,
	connection: null,
	last_disconnect: null,
	stream: { state: 'off' },
	machines: [],
	service_version: null,
	skew_seconds: null,
	stopped: [],
	to_share: [],
	to_share_machine: { instructions: [], friction_policies: [] },
	to_renumber: [],
	renumbered: []
};

const connection = {
	service: { url: 'https://sync.example.com', id: 'svc' },
	machine: { id: 'm1', name: 'mac', slot: 1 },
	machines: [],
	connected_at: '2026-12-01T10:00:00.000Z',
	removed_at: null
};

const live = (others: SyncStatus['machines'] = []): SyncStatus => ({
	connected: true,
	connection,
	last_disconnect: null,
	stream: { state: 'live', since: '2026-12-01T10:00:01.000Z' },
	machines: [
		{
			id: 'm1',
			name: 'mac',
			slot: 1,
			version: '0.4.0',
			status: 'live',
			last_seen: null,
			this: true
		},
		...others
	],
	service_version: '0.4.0',
	skew_seconds: 0,
	stopped: [],
	to_share: [],
	to_share_machine: { instructions: [], friction_policies: [] },
	to_renumber: [],
	renumbered: []
});

const omarchy = {
	id: 'm2',
	name: 'omarchy',
	slot: 2,
	version: '0.4.0',
	status: 'live' as const,
	last_seen: null,
	this: false
};

async function show() {
	render(SyncSettings);
	await settle();
	flushSync();
}

describe('Given a machine that isn’t connected', () => {
	let backend: Backend;

	beforeEach(async () => {
		backend = mockBackend({
			sync_status: () => notConnected,
			sync_connect: () => live()
		});
		await show();
	});

	afterEach(() => clearMocks());

	it('Then Connect waits for an address and a token', () => {
		expect((screen.getByRole('button', { name: 'Connect' }) as HTMLButtonElement).disabled).toBe(
			true
		);
	});

	describe('When the address and token are entered and Connect is pressed', () => {
		beforeEach(async () => {
			const user = userEvent.setup();
			await user.type(
				screen.getByRole('textbox', { name: 'Service address' }),
				'https://sync.example.com'
			);
			await user.type(screen.getByLabelText('Connect token'), 'ocs_connect_abc');
			await user.click(screen.getByRole('button', { name: 'Connect' }));
			await settle();
		});

		it('Then the app connects with that address and token', () => {
			expect(backend.calls.find((call) => call.command === 'sync_connect')?.args).toEqual({
				url: 'https://sync.example.com',
				token: 'ocs_connect_abc',
				workspaces: [],
				machine: { instructions: [], friction_policies: [] },
				renumber: []
			});
		});
	});
});

describe('Given a connect the app refuses', () => {
	beforeEach(async () => {
		mockBackend({
			sync_status: () => notConnected,
			sync_connect: () => {
				throw { code: 'SYNC_TOKEN_INVALID', message: 'Make a new connect token.', details: null };
			}
		});
		await show();
		const user = userEvent.setup();
		await user.type(
			screen.getByRole('textbox', { name: 'Service address' }),
			'https://sync.example.com'
		);
		await user.type(screen.getByLabelText('Connect token'), 'ocs_connect_used');
		await user.click(screen.getByRole('button', { name: 'Connect' }));
		await settle();
	});

	afterEach(() => clearMocks());

	it('Then it shows why', () => {
		expect(screen.getByRole('alert').textContent).toContain('Make a new connect token.');
	});
});

describe('Given a connected machine whose stream is live', () => {
	let backend: Backend;

	beforeEach(async () => {
		backend = mockBackend({
			sync_status: () => live([omarchy]),
			sync_disconnect: () => notConnected
		});
		await show();
	});

	afterEach(() => clearMocks());

	it('Then it says this machine is live', () => {
		expect(screen.getByRole('status').textContent).toContain('Live');
	});

	it('Then it lists the other machine', () => {
		expect(screen.getByText('omarchy')).toBeTruthy();
	});

	it('Then it offers no connect form', () => {
		expect(screen.queryByRole('button', { name: 'Connect' })).toBeNull();
	});

	describe('When Disconnect is pressed', () => {
		beforeEach(async () => {
			await userEvent.setup().click(screen.getByRole('button', { name: 'Disconnect' }));
			await settle();
		});

		it('Then the app disconnects with a reason', () => {
			const call = backend.calls.find((made) => made.command === 'sync_disconnect');
			expect(String(call?.args.reason).length).toBeGreaterThan(0);
		});
	});
});

describe('Given a connected machine whose stream is retrying', () => {
	beforeEach(async () => {
		mockBackend({
			sync_status: () => ({
				...live(),
				stream: { state: 'retrying', why: 'the connection failed', retry_in_seconds: 4 }
			})
		});
		await show();
	});

	afterEach(() => clearMocks());

	it('Then it says when it tries again', () => {
		expect(screen.getByRole('status').textContent).toContain('trying again in 4s');
	});
});

describe('Given the worker reports a change', () => {
	let calls: number;

	beforeEach(async () => {
		calls = 0;
		mockBackend({
			sync_status: () => {
				calls += 1;
				return calls === 1 ? live() : live([omarchy]);
			}
		});
		await show();
		await emit('sync-changed');
		await settle();
		flushSync();
	});

	afterEach(() => clearMocks());

	it('Then the machines are read again', () => {
		expect(screen.getByText('omarchy')).toBeTruthy();
	});
});

describe('Given a machine with workspaces that isn\u2019t connected', () => {
	beforeEach(async () => {
		mockBackend({ sync_status: () => ({ ...notConnected, to_share: ['orc-notes', 'docs'] }) });
		await show();
	});

	afterEach(() => clearMocks());

	it('Then it says connecting shares them, by name', () => {
		expect(screen.getByText(/orc-notes, docs/).textContent).toContain('shares every workspace');
	});

	it('Then its button says it shares them', () => {
		expect(screen.getByRole('button', { name: 'Connect and share' })).toBeTruthy();
	});
});

describe('Given a machine whose instructions connecting renumbers', () => {
	let backend: Backend;

	beforeEach(async () => {
		backend = mockBackend({
			sync_status: () => ({
				...notConnected,
				to_share: ['orc-notes'],
				to_share_machine: { instructions: ['i10'], friction_policies: [] },
				to_renumber: [{ from: 'i3', to: 'i10' }]
			}),
			sync_connect: () => live()
		});
		await show();
	});

	afterEach(() => clearMocks());

	it('Then it lists each instruction, old number to new', () => {
		expect(
			screen.getByRole('list', { name: 'Instructions renumbered on connect' }).textContent
		).toContain('i3 → i10');
	});

	it('Then it says it shares the machine’s own instructions read-only', () => {
		expect(document.getElementById('sync-share-machine')?.textContent).toContain('read-only: i10');
	});

	it('Then Connect and share is described by every list it agrees to', () => {
		expect(
			screen.getByRole('button', { name: 'Connect and share' }).getAttribute('aria-describedby')
		).toBe('sync-share sync-share-machine sync-renumber');
	});

	it('Then Connect and share comes after the lists', () => {
		const button = screen.getByRole('button', { name: 'Connect and share' });
		const list = screen.getByRole('list', { name: 'Instructions renumbered on connect' });
		expect(list.compareDocumentPosition(button) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
	});

	describe('When Connect and share is pressed', () => {
		beforeEach(async () => {
			const user = userEvent.setup();
			await user.type(
				screen.getByRole('textbox', { name: 'Service address' }),
				'https://sync.example.com'
			);
			await user.type(screen.getByLabelText('Connect token'), 'ocs_connect_abc');
			await user.click(screen.getByRole('button', { name: 'Connect and share' }));
			await settle();
		});

		it('Then it connects sharing and renumbering exactly what it listed', () => {
			const call = backend.calls.find((made) => made.command === 'sync_connect');
			expect([call?.args.workspaces, call?.args.machine, call?.args.renumber]).toEqual([
				['orc-notes'],
				{ instructions: ['i10'], friction_policies: [] },
				[{ from: 'i3', to: 'i10' }]
			]);
		});
	});
});

describe('Given a connected machine whose instructions connecting renumbered', () => {
	beforeEach(async () => {
		mockBackend({
			sync_status: () => ({ ...live(), renumbered: [{ from: 'i3', to: 'i10' }] })
		});
		await show();
	});

	afterEach(() => clearMocks());

	it('Then it lists each instruction, old number to new', () => {
		expect(
			screen.getByRole('list', { name: 'Instructions renumbered on connect' }).textContent
		).toContain('i3 → i10');
	});
});

describe('Given a machine whose last disconnect paused it', () => {
	beforeEach(async () => {
		mockBackend({
			sync_status: () => ({
				...notConnected,
				last_disconnect: {
					at: '2026-12-02T10:00:00.000Z',
					reason: 'Travelling.',
					service_url: 'https://sync.example.com',
					machine_name: 'mac',
					paused: connection
				}
			})
		});
		await show();
	});

	afterEach(() => clearMocks());

	it('Then it says the machine keeps recording its writes', () => {
		expect(screen.getByText(/keeps recording its writes/)).toBeTruthy();
	});

	it('Then Last disconnected follows another row, so its divider draws', () => {
		const row = screen.getByText('Last disconnected').closest('.row');
		expect(row?.previousElementSibling?.classList.contains('row')).toBe(true);
	});
});

describe('Given a machine that left sync, disconnecting after the admin removed it', () => {
	beforeEach(async () => {
		mockBackend({
			sync_status: () => ({
				...notConnected,
				last_disconnect: {
					at: '2026-12-03T10:00:00.000Z',
					reason: 'Removed from sync.',
					service_url: 'https://sync.example.com',
					machine_name: 'mac',
					paused: null
				}
			})
		});
		await show();
	});

	afterEach(() => clearMocks());

	it('Then it says the machine left sync', () => {
		expect(screen.getByText(/Left sync/)).toBeTruthy();
	});
});

describe('Given a connected machine the admin removed', () => {
	beforeEach(async () => {
		mockBackend({
			sync_status: () => ({
				...live(),
				connection: { ...connection, removed_at: '2026-12-03T10:00:00.000Z' }
			})
		});
		await show();
	});

	afterEach(() => clearMocks());

	it('Then it says disconnecting leaves sync', () => {
		expect(screen.getByText(/Disconnecting\s+leaves sync/)).toBeTruthy();
	});
});

describe('Given a connected machine whose clock is two minutes ahead of the service', () => {
	beforeEach(async () => {
		mockBackend({ sync_status: () => ({ ...live(), skew_seconds: 120 }) });
		await show();
	});

	afterEach(() => clearMocks());

	it('Then it warns that the clock is off', () => {
		expect(screen.getByText(/clock is 120 seconds ahead/)).toBeTruthy();
	});
});

describe('Given a connected machine whose copy of another machine stopped', () => {
	beforeEach(async () => {
		mockBackend({
			sync_status: () => ({
				...live([omarchy]),
				stopped: [{ machine: 'm2', seq: 7, why: 'its body is version 9' }]
			})
		});
		await show();
	});

	afterEach(() => clearMocks());

	it('Then it says which machine stopped, and why', () => {
		expect(screen.getByText(/omarchy stopped at operation 7: its body is version 9/)).toBeTruthy();
	});
});

describe('Given a connected machine', () => {
	describe('When Sync now is pressed and the service answers', () => {
		beforeEach(async () => {
			mockBackend({
				sync_status: () => live(),
				sync_now: () => ({
					sent: 1,
					received: 2,
					applied: 2,
					waiting: 0,
					seq: 3,
					stopped: [],
					summary: 'Sent 1 and received 2 operations.'
				})
			});
			await show();
			await userEvent.setup().click(screen.getByRole('button', { name: 'Sync now' }));
			await settle();
		});

		afterEach(() => clearMocks());

		it('Then it says how many it sent and received', () => {
			expect(screen.getByText('Sent 1 and received 2 operations.')).toBeTruthy();
		});
	});

	describe("When Sync now is pressed and the service doesn't answer", () => {
		beforeEach(async () => {
			mockBackend({
				sync_status: () => live(),
				sync_now: () => {
					throw {
						code: 'SYNC_SERVICE_UNREACHABLE',
						message: "the sync service at https://sync.example.com didn't answer",
						details: null
					};
				}
			});
			await show();
			await userEvent.setup().click(screen.getByRole('button', { name: 'Sync now' }));
			await settle();
		});

		afterEach(() => clearMocks());

		it('Then it says why it couldn’t', () => {
			expect(screen.getByText(/didn't answer/)).toBeTruthy();
		});
	});
});
