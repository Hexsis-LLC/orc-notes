import { render, screen } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { emit } from '@tauri-apps/api/event';
import { flushSync } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { SyncStatus } from '$lib/api';
import { clearMocks, mockBackend, type Backend, type Handlers } from '$lib/api/testing';
import { localDateTime } from '$lib/format/time';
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
	update_required: null,
	old_changes: null,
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
	update_required: null,
	old_changes: null,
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
				renumber: [],
				abandon_deletes: []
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

describe('Given a connected machine that is catching up', () => {
	beforeEach(async () => {
		mockBackend({ sync_status: () => ({ ...live(), stream: { state: 'catching_up' } }) });
		await show();
	});

	afterEach(() => clearMocks());

	it('Then its stream says so', () => {
		expect(screen.getByRole('status').textContent).toContain('Catching up…');
	});
});

describe("Given a connected machine that can't save another machine's work", () => {
	beforeEach(async () => {
		mockBackend({
			sync_status: () => ({
				...live(),
				stream: { state: 'unsaved', why: 'database or disk is full', retry_in_seconds: 4 }
			})
		});
		await show();
	});

	afterEach(() => clearMocks());

	it("Then it says it couldn't save here and when it tries again", () => {
		expect(screen.getByRole('status').textContent).toContain(
			"Couldn't save here; trying again in 4s"
		);
	});

	it('Then it says why and what to do', () => {
		expect(document.body.textContent).toMatch(
			/database or disk is full\. Free up disk space if the disk is full\. Nothing is lost: the work comes\s+again\./
		);
	});

	it("Then it doesn't claim that writes here still commit", () => {
		expect(document.body.textContent).not.toContain('Writes here still commit');
	});
});

// Connected before the CLI created the database, as from Settings › Sync on a
// fresh install, or while it's at an older schema the CLI has yet to update:
// the app never creates or updates it (issue #214, ADR 0007).
describe('Given a connected machine waiting for the CLI to create or update the database', () => {
	beforeEach(async () => {
		mockBackend({
			sync_status: () => ({
				...live(),
				machines: [],
				stream: { state: 'waiting_for_database' }
			})
		});
		await show();
	});

	afterEach(() => clearMocks());

	it('Then its stream says it waits for the CLI to create or update the database', () => {
		expect(screen.getByRole('status').textContent).toContain(
			'Waiting for the CLI to create or update the database'
		);
	});

	it('Then it names the command that creates the database', () => {
		expect(screen.getByText('orcnotes skills ack', { selector: 'code' })).toBeTruthy();
	});

	it('Then it says the next orcnotes command updates an older database', () => {
		expect(document.body.textContent).toMatch(/the\s+next\s+orcnotes\s+command updates it/);
	});

	it('Then Sync now is disabled', () => {
		expect((screen.getByRole('button', { name: 'Sync now' }) as HTMLButtonElement).disabled).toBe(
			true
		);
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

describe('Given a machine with global friction policies that isn\u2019t connected', () => {
	/** Shows what connecting shares of the machine's own. */
	async function sharing(instructions: string[]) {
		const own = { instructions, friction_policies: ['all: fix'] };
		mockBackend({ sync_status: () => ({ ...notConnected, to_share_machine: own }) });
		await show();
	}

	afterEach(() => clearMocks());

	it('Then it says they apply only on this machine', async () => {
		await sharing([]);
		expect(alsoShared()).toBe(
			"Connecting also shares this machine's own global friction policies with your other machines, which can't change them: all: fix. Global friction policies apply only on this machine."
		);
	});

	it('When it has instructions too, then it says where each applies', async () => {
		await sharing(['i10']);
		expect(alsoShared()).toBe(
			"Connecting also shares this machine's own instructions and global friction policies with your other machines, which can't change them: i10, all: fix. Global and harness instructions apply on every connected machine, and those kept to one machine only there. Global friction policies apply only on this machine."
		);
	});
});

describe('Given a machine whose instructions connecting renumbers', () => {
	let backend: Backend;

	beforeEach(async () => {
		backend = mockBackend({
			sync_status: () => ({
				...notConnected,
				update_required: null,
				old_changes: null,
				to_share: ['orc-notes'],
				to_share_machine: { instructions: ['i10'], friction_policies: [] },
				to_renumber: [{ from: 'i3', to: 'i10' }]
			}),
			sync_connect: () => live()
		});
		await show();
	});

	afterEach(() => clearMocks());

	it('When the renumbering is expanded, then it lists each instruction, old number to new', async () => {
		await userEvent.setup().click(screen.getByText('1 instruction gets a new number'));
		expect(
			screen.getByRole('list', { name: 'Instructions renumbered on connect' }).textContent
		).toContain('i3 → i10');
	});

	it('Then it says the machine’s own instructions apply on every connected machine', () => {
		expect(alsoShared()).toBe(
			"Connecting also shares this machine's own instructions with your other machines, which can't change them: i10. Global and harness instructions apply on every connected machine, and those kept to one machine only there."
		);
	});

	it('Then Connect and share is described by every list it agrees to', () => {
		expect(
			screen.getByRole('button', { name: 'Connect and share' }).getAttribute('aria-describedby')
		).toBe('sync-share sync-share-machine sync-renumber');
	});

	it('Then Connect and share comes after the lists', () => {
		const button = screen.getByRole('button', { name: 'Connect and share' });
		const renumbering = screen.getByText('1 instruction gets a new number');
		expect(
			renumbering.compareDocumentPosition(button) & Node.DOCUMENT_POSITION_FOLLOWING
		).toBeTruthy();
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

	it('When the renumbering is expanded, then it lists each instruction, old number to new', async () => {
		await userEvent.setup().click(screen.getByText('1 instruction got a new number'));
		expect(
			screen.getByRole('list', { name: 'Instructions renumbered on connect' }).textContent
		).toContain('i3 → i10');
	});
});

describe('Given a machine that isn’t connected, with 25 instructions connecting renumbers', () => {
	let backend: Backend;

	beforeEach(async () => {
		observeIntersections();
		backend = mockBackend({
			sync_status: () => ({ ...notConnected, to_share: ['orc-notes'], to_renumber: moves(25) }),
			sync_connect: () => live()
		});
		await show();
	});

	afterEach(() => {
		clearMocks();
		vi.unstubAllGlobals();
	});

	it('Then it says how many instructions get new numbers', () => {
		expect(screen.getByText('25 instructions get new numbers')).toBeTruthy();
	});

	it('Then the list starts collapsed', () => {
		expect(screen.queryByRole('list', { name: 'Instructions renumbered on connect' })).toBeNull();
	});

	it('Then the explanation shows while the list is collapsed', () => {
		expect(screen.getByText(/Connecting gives these instructions new numbers first/)).toBeTruthy();
	});

	describe('When the renumbering is expanded', () => {
		beforeEach(async () => {
			await userEvent.setup().click(screen.getByText('25 instructions get new numbers'));
		});

		it('Then it shows the first 20 instructions only', () => {
			expect(renumberedLines()).toHaveLength(20);
		});

		it('Then its lines scroll in a box the keyboard can reach', () => {
			expect(
				screen.getByRole('region', { name: 'Renumbered instructions' }).getAttribute('tabindex')
			).toBe('0');
		});
	});

	describe('When Connect and share is pressed with the list collapsed', () => {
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

		it('Then it connects renumbering every instruction it listed', () => {
			const call = backend.calls.find((made) => made.command === 'sync_connect');
			expect(call?.args.renumber).toEqual(moves(25));
		});
	});
});

describe('Given an expanded renumbering of 25 instructions before connecting', () => {
	let intersections: Intersections;

	beforeEach(async () => {
		intersections = observeIntersections();
		mockBackend({ sync_status: () => ({ ...notConnected, to_renumber: moves(25) }) });
		await show();
		await userEvent.setup().click(screen.getByText('25 instructions get new numbers'));
	});

	afterEach(() => {
		clearMocks();
		vi.unstubAllGlobals();
	});

	it('When the end of the list scrolls into view, then it shows the next instructions', async () => {
		intersections.reveal();
		await settle();
		flushSync();
		expect(renumberedLines()).toHaveLength(25);
	});

	describe('When Show 5 more is pressed', () => {
		beforeEach(async () => {
			await userEvent.setup().click(screen.getByRole('button', { name: 'Show 5 more' }));
			await settle();
			flushSync();
		});

		it('Then it shows all 25 instructions', () => {
			expect(renumberedLines()).toHaveLength(25);
		});

		it('Then the first new line has focus', () => {
			expect(document.activeElement?.textContent).toBe('i21 → i121');
		});
	});
});

describe('Given a machine that isn’t connected, with workspaces to share and nothing to renumber', () => {
	beforeEach(async () => {
		mockBackend({ sync_status: () => ({ ...notConnected, to_share: ['orc-notes'] }) });
		await show();
	});

	afterEach(() => clearMocks());

	it('Then the Connect row says it shares what’s listed, without renumbering', () => {
		expect(screen.getByText('Connecting shares what’s listed above, once.')).toBeTruthy();
	});
});

describe('Given a machine that isn’t connected, with 3 instructions connecting renumbers', () => {
	beforeEach(async () => {
		observeIntersections();
		mockBackend({ sync_status: () => ({ ...notConnected, to_renumber: moves(3) }) });
		await show();
	});

	afterEach(() => {
		clearMocks();
		vi.unstubAllGlobals();
	});

	describe('When the renumbering is expanded', () => {
		beforeEach(async () => {
			await userEvent.setup().click(screen.getByText('3 instructions get new numbers'));
		});

		it('Then it shows all three instructions', () => {
			expect(renumberedLines()).toHaveLength(3);
		});

		it('Then it offers no more to show', () => {
			expect(screen.queryByRole('button', { name: /^Show \d+ more$/ })).toBeNull();
		});
	});
});

describe('Given a connected machine whose connect renumbered 25 instructions', () => {
	beforeEach(async () => {
		observeIntersections();
		mockBackend({ sync_status: () => ({ ...live(), renumbered: moves(25) }) });
		await show();
	});

	afterEach(() => {
		clearMocks();
		vi.unstubAllGlobals();
	});

	it('Then it says how many instructions got new numbers', () => {
		expect(screen.getByText('25 instructions got new numbers')).toBeTruthy();
	});

	it('Then the list starts collapsed', () => {
		expect(screen.queryByRole('list', { name: 'Instructions renumbered on connect' })).toBeNull();
	});

	it('Then the note shows while the list is collapsed', () => {
		expect(screen.getByText(/An old number answers with its new one/)).toBeTruthy();
	});

	describe('When the renumbering is expanded', () => {
		beforeEach(async () => {
			await userEvent.setup().click(screen.getByText('25 instructions got new numbers'));
		});

		it('Then it shows the first 20 instructions only', () => {
			expect(renumberedLines()).toHaveLength(20);
		});
	});
});

describe('Given a connected machine whose expanded renumbering holds 25 instructions', () => {
	let intersections: Intersections;

	beforeEach(async () => {
		intersections = observeIntersections();
		mockBackend({ sync_status: () => ({ ...live(), renumbered: moves(25) }) });
		await show();
		await userEvent.setup().click(screen.getByText('25 instructions got new numbers'));
	});

	afterEach(() => {
		clearMocks();
		vi.unstubAllGlobals();
	});

	it('When the end of the list scrolls into view, then it shows the next instructions', async () => {
		intersections.reveal();
		await settle();
		flushSync();
		expect(renumberedLines()).toHaveLength(25);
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

	it('Then it says in one plain line which machine stopped, and where', () => {
		expect(
			screen.getByText(
				"omarchy's copy stopped at the service's operation 7: this copy couldn't apply it. The details say why."
			)
		).toBeTruthy();
	});

	it('Then the reason itself waits, collapsed, under Details', () => {
		const reason = screen.getByText('its body is version 9');
		expect((reason.closest('details') as HTMLDetailsElement).open).toBe(false);
	});

	it('Then it says the copy starts again on another version, at the next Sync now', () => {
		expect(
			screen.getByText(/starts again once this machine runs another version of Orc Notes/)
		).toBeTruthy();
	});
});

// Review round 1 of PR #240, M1: while the app is live, Settings › Sync is
// where a person learns the machine stopped (sync-service FR-021, FR-050).
describe("Given a connected machine that stopped at an operation this build can't read", () => {
	beforeEach(async () => {
		mockBackend({
			sync_status: () => ({
				...live([omarchy]),
				update_required: {
					seq: 9,
					op: 'op9',
					machine: 'm2',
					kind: 'entry.teleport',
					why: "its body is version 9, which this build doesn't read",
					version: '0.6.0'
				}
			})
		});
		await show();
	});

	afterEach(() => clearMocks());

	it('Then it says in one plain line where this machine stopped', () => {
		expect(
			screen.getByText(
				"This machine stopped at the sync service's operation 9, from omarchy, which Orc Notes 0.6.0 can't read."
			)
		).toBeTruthy();
	});

	it('Then it says to update Orc Notes, then press Sync now', () => {
		expect(screen.getByText(/Update Orc Notes, then press Sync now/)).toBeTruthy();
	});

	// Review round 2 of PR #240, L2.
	it('Then it says nothing after the stop applies here until Orc Notes is updated', () => {
		expect(
			screen.getByText(/Nothing after it applies here until Orc Notes is updated/)
		).toBeTruthy();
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
					retrying: [],
					ignored: [],
					rebuilt: false,
					resent: 0,
					copied: 0,
					dropped: 0,
					summary: 'Sent 1 and received 2 operations.'
				})
			});
			await show();
			await userEvent.setup().click(screen.getByRole('button', { name: 'Sync now' }));
			await settle();
		});

		afterEach(() => clearMocks());

		it('Then it says how many it sent and received', () => {
			expect(screen.getByText('Sent 1 operation and received 2 operations.')).toBeTruthy();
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

/** `count` renumberings, i1 → i101 onward. */
function moves(count: number) {
	return Array.from({ length: count }, (_, n) => ({ from: `i${n + 1}`, to: `i${n + 101}` }));
}

function renumberedLines() {
	return screen
		.getByRole('list', { name: 'Instructions renumbered on connect' })
		.querySelectorAll('li');
}

type Intersections = { reveal: () => void };

/**
 * Stands in for IntersectionObserver, which jsdom lacks: `reveal` tells every
 * observer still watching that its elements scrolled into view.
 */
function observeIntersections(): Intersections {
	const observers: Stub[] = [];
	class Stub {
		targets: Element[] = [];
		constructor(readonly callback: IntersectionObserverCallback) {
			observers.push(this);
		}
		observe(target: Element) {
			this.targets.push(target);
		}
		unobserve() {}
		disconnect() {
			this.targets = [];
		}
		takeRecords() {
			return [];
		}
	}
	vi.stubGlobal('IntersectionObserver', Stub);
	return {
		reveal() {
			for (const observer of observers) {
				const seen = observer.targets.map(
					(target) => ({ target, isIntersecting: true }) as IntersectionObserverEntry
				);
				if (seen.length > 0) observer.callback(seen, observer as unknown as IntersectionObserver);
			}
		}
	};
}

describe('Given a connected machine whose Sync now is still running', () => {
	beforeEach(async () => {
		mockBackend({
			sync_status: () => live(),
			sync_now: () => new Promise(() => {})
		});
		await show();
		await userEvent.setup().click(screen.getByRole('button', { name: 'Sync now' }));
		flushSync();
	});

	afterEach(() => clearMocks());

	it('Then its button says Syncing… and is disabled', () => {
		const button = screen.getByRole('button', { name: 'Syncing…' }) as HTMLButtonElement;
		expect(button.disabled).toBe(true);
	});

	it('Then Disconnect is disabled', () => {
		const button = screen.getByRole('button', { name: 'Disconnect' }) as HTMLButtonElement;
		expect(button.disabled).toBe(true);
	});
});

describe('Given a Sync now that found a copy of another machine stopped', () => {
	beforeEach(async () => {
		mockBackend({
			sync_status: () => live([omarchy]),
			sync_now: () => ({
				sent: 0,
				received: 1,
				applied: 0,
				waiting: 0,
				seq: 3,
				stopped: [{ machine: 'm2', seq: 3, why: 'its body is version 9' }],
				retrying: [],
				ignored: [],
				rebuilt: false,
				resent: 0,
				copied: 0,
				dropped: 0,
				summary: 'unused'
			})
		});
		await show();
		await userEvent.setup().click(screen.getByRole('button', { name: 'Sync now' }));
		await settle();
	});

	afterEach(() => clearMocks());

	it('Then it names the machine, not its ID, in plain words', () => {
		expect(
			screen.getByText(/omarchy's work stopped updating here at the service's operation 3/)
		).toBeTruthy();
	});

	it('Then it leaves the reason itself out of what Sync now says', () => {
		expect(screen.queryByText(/stopped updating here.*its body is version 9/)).toBeNull();
	});
});

/** Shows Settings › Sync while `old_changes` keeps old changes on the service. */
async function showHeldBack(old_changes: SyncStatus['old_changes']) {
	mockBackend({ sync_status: () => ({ ...live([omarchy]), old_changes }) });
	await show();
}

describe('Given old changes that a machine on an older release keeps on the service', () => {
	const why = 'Old changes stay on the service until omarchy updates Orc Notes.';
	const way_out =
		"Update it to 0.10.0 or later, or, if it's gone, remove it from the service in its web UI.";

	beforeEach(() =>
		showHeldBack({
			reason: 'machines',
			machines: [{ name: 'omarchy', version: '0.8.0' }],
			why,
			way_out
		})
	);

	afterEach(() => clearMocks());

	it('Then it says which machine they wait for', () => {
		expect(screen.getByText(why)).toBeTruthy();
	});

	it('Then it says how to go on', () => {
		expect(screen.getByText(way_out)).toBeTruthy();
	});
});

describe('Given old changes on a service that can’t drop them', () => {
	const way_out = 'Upgrade your sync service to 0.10.0 or later.';

	beforeEach(() =>
		showHeldBack({
			reason: 'service',
			why: "Old changes stay on the service until it's upgraded.",
			way_out
		})
	);

	afterEach(() => clearMocks());

	it('Then it says which release to upgrade it to', () => {
		expect(screen.getByText(way_out)).toBeTruthy();
	});
});

describe('Given old changes the service refused to drop', () => {
	const again_at = '2026-12-27T10:00:00.000Z';

	beforeEach(() =>
		showHeldBack({
			reason: 'refused',
			code: 'REPLACED_MISMATCH',
			message: "That isn't one full copy.",
			again_at,
			why: "The sync service refused to drop old changes (REPLACED_MISMATCH: That isn't one full copy).",
			way_out: `Nothing is lost. This machine tries again with a new copy after ${again_at}.`
		})
	);

	afterEach(() => clearMocks());

	it('Then it says so in plain words', () => {
		expect(screen.getByText("The sync service couldn't drop old changes.")).toBeTruthy();
	});

	it('Then it says when this machine tries again, in the person’s own time', () => {
		expect(
			screen.getByText(
				`Nothing is lost. This machine tries again with a new copy after ${localDateTime(again_at)}.`
			)
		).toBeTruthy();
	});
});

describe('Given a refusal whose time to try again has passed', () => {
	const way_out = 'Nothing is lost. This machine tries again with a new copy at the next sync.';

	beforeEach(() =>
		showHeldBack({
			reason: 'refused',
			code: 'REPLACED_MISMATCH',
			message: "That isn't one full copy.",
			again_at: null,
			why: "The sync service refused to drop old changes (REPLACED_MISMATCH: That isn't one full copy).",
			way_out
		})
	);

	afterEach(() => clearMocks());

	it('Then it says this machine tries again at the next sync', () => {
		expect(screen.getByText(way_out)).toBeTruthy();
	});
});

describe('Given nothing that keeps old changes on the service', () => {
	afterEach(() => clearMocks());

	it('Then Sync says nothing about them', async () => {
		await showHeldBack(null);

		expect(screen.queryByText('Old changes')).toBeNull();
	});
});

/** What a Sync now did, with nothing sent or received unless `changes` says. */
function syncedNow(changes: Record<string, unknown> = {}) {
	return {
		sent: 0,
		received: 0,
		applied: 0,
		waiting: 0,
		seq: 3,
		stopped: [],
		retrying: [],
		ignored: [],
		rebuilt: false,
		resent: 0,
		copied: 0,
		dropped: 0,
		summary: 'unused',
		...changes
	};
}

/** Shows Settings › Sync with Sync now answering `syncNow`, and presses it. */
async function pressSyncNow(syncNow: Handlers['sync_now']) {
	mockBackend({ sync_status: () => live(), sync_now: syncNow });
	await show();
	await userEvent.setup().click(screen.getByRole('button', { name: 'Sync now' }));
	await settle();
}

describe('Given a Sync now that left one operation waiting', () => {
	beforeEach(() => pressSyncNow(() => syncedNow({ waiting: 1 })));

	afterEach(() => clearMocks());

	it('Then it says it in the singular', () => {
		expect(screen.getByText(/1 operation still waits to be sent\./)).toBeTruthy();
	});
});

describe('Given a Sync now that sent again what the service had lost', () => {
	beforeEach(() => pressSyncNow(() => syncedNow({ sent: 2, resent: 2 })));

	afterEach(() => clearMocks());

	it('Then it says how many the service had lost', () => {
		expect(screen.getByText(/had lost 2 of this machine's operations/)).toBeTruthy();
	});
});

describe('Given a Sync now that had old changes dropped', () => {
	beforeEach(() => pressSyncNow(() => syncedNow({ sent: 9, copied: 1, dropped: 2010 })));

	afterEach(() => clearMocks());

	it('Then it says how many went, and why', () => {
		expect(
			screen.getByText(
				/The sync service dropped 2010 old changes that this machine's full copy replaces\./
			)
		).toBeTruthy();
	});
});

describe('Given a Sync now that rebuilt the copies of the other machines', () => {
	beforeEach(() => pressSyncNow(() => syncedNow({ received: 4, rebuilt: true })));

	afterEach(() => clearMocks());

	it('Then it says it fetched the other machines’ work again', () => {
		expect(screen.getByText(/fetched the other machines' work again/)).toBeTruthy();
	});
});

describe('Given a Sync now the service refused for an operation it doesn’t read', () => {
	beforeEach(() =>
		pressSyncNow(() => {
			throw {
				code: 'SYNC_OPERATION_REFUSED',
				message: 'refused (UNSUPPORTED_OPERATION)',
				details: { service_code: 'UNSUPPORTED_OPERATION' }
			};
		})
	);

	afterEach(() => clearMocks());

	it('Then it says the service needs upgrading', () => {
		expect(screen.getByText(/needs upgrading/)).toBeTruthy();
	});
});

describe('Given a Sync now the service refused for disagreeing about what was sent', () => {
	beforeEach(() =>
		pressSyncNow(() => {
			throw {
				code: 'SYNC_OPERATION_REFUSED',
				message: 'refused (OP_CONFLICT)',
				details: { service_code: 'OP_CONFLICT' }
			};
		})
	);

	afterEach(() => clearMocks());

	it('Then it says this machine and the service disagree', () => {
		expect(screen.getByText(/disagree about what this machine sent/)).toBeTruthy();
	});

	it('Then it names where to report it', () => {
		expect(screen.getByText(/github\.com\/Hexsis-LLC\/orc-notes\/issues/)).toBeTruthy();
	});
});

describe("Given a Sync now the service refused because this machine's database lacks what it sent", () => {
	beforeEach(() =>
		pressSyncNow(() => {
			throw {
				code: 'SYNC_OPERATION_REFUSED',
				message: 'refused (SEQ_CONFLICT)',
				details: { service_code: 'SEQ_CONFLICT' }
			};
		})
	);

	afterEach(() => clearMocks());

	it('Then it says to remove this machine and add it again', () => {
		expect(screen.getByText(/remove this machine .* and add it again/)).toBeTruthy();
	});
});

describe('Given a refused Sync now still showing', () => {
	/** Connected again after the refusal, which gives a new machine ID and time. */
	const reconnected: SyncStatus = {
		...live(),
		connection: {
			...connection,
			machine: { ...connection.machine, id: 'm3' },
			connected_at: '2026-12-23T10:00:00.000Z'
		}
	};
	let status: SyncStatus;

	beforeEach(async () => {
		status = live();
		mockBackend({
			sync_status: () => status,
			sync_now: () => {
				throw {
					code: 'SYNC_OPERATION_REFUSED',
					message: 'refused (SEQ_CONFLICT)',
					details: { service_code: 'SEQ_CONFLICT' }
				};
			},
			sync_disconnect: () => (status = notConnected),
			sync_connect: () => (status = reconnected)
		});
		await show();
		await userEvent.setup().click(screen.getByRole('button', { name: 'Sync now' }));
		await settle();
	});

	afterEach(() => clearMocks());

	/** The CLI connects or disconnects, and the page hears of it. */
	async function changedInATerminal(changed: SyncStatus) {
		status = changed;
		await emit('sync-changed');
		await settle();
		flushSync();
	}

	it('When the app disconnects it and a terminal connects it then Sync now shows without the refusal', async () => {
		await userEvent.setup().click(screen.getByRole('button', { name: 'Disconnect' }));
		await settle();
		await changedInATerminal(reconnected);

		expect(screen.getByRole('button', { name: 'Sync now' })).toBeTruthy();
		expect(screen.queryByText(/remove this machine/)).toBeNull();
	});

	it('When a terminal disconnects it and the app connects it then Sync now shows without the refusal', async () => {
		await changedInATerminal(notConnected);
		const user = userEvent.setup();
		await user.type(
			screen.getByRole('textbox', { name: 'Service address' }),
			'https://sync.example.com'
		);
		await user.type(screen.getByLabelText('Connect token'), 'ocs_connect_new');
		await user.click(screen.getByRole('button', { name: 'Connect' }));
		await settle();

		expect(screen.getByRole('button', { name: 'Sync now' })).toBeTruthy();
		expect(screen.queryByText(/remove this machine/)).toBeNull();
	});

	it('When a terminal does the whole reconnect then Sync now shows without the refusal', async () => {
		await changedInATerminal(reconnected);

		expect(screen.getByRole('button', { name: 'Sync now' })).toBeTruthy();
		expect(screen.queryByText(/remove this machine/)).toBeNull();
	});

	it('When the status refreshes with the same connection then the refusal still shows', async () => {
		await changedInATerminal({ ...live([omarchy]), connection: structuredClone(connection) });

		expect(screen.getByText(/remove this machine/)).toBeTruthy();
	});
});

describe('Given a Sync now the service refused because the admin removed this machine', () => {
	let statusReads = 0;

	beforeEach(async () => {
		statusReads = 0;
		mockBackend({
			sync_status: () => {
				statusReads += 1;
				return live();
			},
			sync_now: () => {
				throw { code: 'SYNC_MACHINE_REMOVED', message: 'removed', details: null };
			}
		});
		await show();
		statusReads = 0;
		await userEvent.setup().click(screen.getByRole('button', { name: 'Sync now' }));
		await settle();
	});

	afterEach(() => clearMocks());

	it('Then it reads the sync status again', () => {
		expect(statusReads).toBeGreaterThan(0);
	});
});

/** `SYNC_DELETE_UNSENT`, as the core refuses a step that drops an unsent delete. */
const unsentRefusal = {
	code: 'SYNC_DELETE_UNSENT',
	message:
		"the user deleted the workspaces 'tmp-scratch' here, but their deletes haven't reached https://old.example.com yet",
	details: {
		workspaces: ['tmp-scratch'],
		service: 'https://old.example.com',
		step: 'switch',
		to: 'https://new.example.com',
		can_send: true,
		token_used: true
	}
};

/** The same refusal for disconnecting a connection the service removed, before any token. */
const leaveRefusal = {
	...unsentRefusal,
	details: {
		workspaces: ['tmp-scratch'],
		service: 'https://old.example.com',
		step: 'leave',
		to: null,
		can_send: false,
		token_used: false
	}
};

describe('Given a connect refused because a delete waits unsent for the old service', () => {
	let backend: Backend;
	const user = userEvent.setup();

	beforeEach(async () => {
		// The service takes each connect token once, as the real one does.
		const used = new Set<string>();
		backend = mockBackend({
			sync_status: () => notConnected,
			sync_connect: ({ token, abandon_deletes }) => {
				if (used.has(String(token)))
					throw { code: 'SYNC_TOKEN_INVALID', message: 'Used already.', details: null };
				used.add(String(token));
				if ((abandon_deletes as string[]).length === 0) throw unsentRefusal;
				return live();
			}
		});
		await show();
		await user.type(
			screen.getByRole('textbox', { name: 'Service address' }),
			'https://new.example.com'
		);
		await user.type(screen.getByLabelText('Connect token'), 'ocs_connect_abc');
		await user.click(screen.getByRole('button', { name: 'Connect' }));
		await settle();
	});

	afterEach(() => clearMocks());

	it("Then it shows the refusal in the app's own words", () => {
		expect(screen.getByRole('alert').textContent).toMatch(/^\s*You deleted tmp-scratch here/);
	});

	it('Then it shows the old service in the mono face', () => {
		expect(
			screen.getAllByText('https://old.example.com', { selector: 'code' }).length
		).toBeGreaterThan(0);
	});

	it('Then it says the refused connect used up the connect token', () => {
		expect(screen.getByRole('alert').textContent).toContain('This used up the connect token.');
	});

	it('Then it offers to abandon the delete', () => {
		expect(screen.getByRole('button', { name: 'Abandon the delete…' })).toBeTruthy();
	});

	describe('When Abandon the delete… is pressed', () => {
		beforeEach(async () => {
			await user.click(screen.getByRole('button', { name: 'Abandon the delete…' }));
			await settle();
		});

		it('Then the dialog says the old service keeps the workspace for good', () => {
			expect(screen.getByRole('dialog').textContent).toContain('for good');
		});

		it('Then Abandon and connect waits for the name', () => {
			expect(
				(screen.getByRole('button', { name: 'Abandon and connect' }) as HTMLButtonElement).disabled
			).toBe(true);
		});

		describe("When only the workspace's name is typed", () => {
			beforeEach(async () => {
				await user.type(screen.getByRole('textbox', { name: /Type tmp-scratch/ }), 'tmp-scratch');
			});

			it('Then Abandon and connect waits for a new connect token', () => {
				expect(
					(screen.getByRole('button', { name: 'Abandon and connect' }) as HTMLButtonElement)
						.disabled
				).toBe(true);
			});
		});

		describe('When the retry is refused another way, with the used-up token typed again', () => {
			beforeEach(async () => {
				await user.type(screen.getByRole('textbox', { name: /Type tmp-scratch/ }), 'tmp-scratch');
				await user.type(screen.getByLabelText(/New connect token/), 'ocs_connect_abc');
				await user.click(screen.getByRole('button', { name: 'Abandon and connect' }));
				await settle();
			});

			it('Then Abandon the delete… is still offered', () => {
				expect(screen.getByRole('button', { name: 'Abandon the delete…' })).toBeTruthy();
			});

			it('Then the error shows', () => {
				expect(screen.getByText('Used already.')).toBeTruthy();
			});
		});

		describe("When the workspace's name and a new connect token are typed and Abandon and connect is pressed", () => {
			beforeEach(async () => {
				await user.type(screen.getByRole('textbox', { name: /Type tmp-scratch/ }), 'tmp-scratch');
				await user.type(screen.getByLabelText(/New connect token/), 'ocs_connect_fresh');
				await user.click(screen.getByRole('button', { name: 'Abandon and connect' }));
				await settle();
			});

			it("Then it connects abandoning that workspace's delete", () => {
				const calls = backend.calls.filter((made) => made.command === 'sync_connect');
				expect(calls.at(-1)?.args.abandon_deletes).toEqual(['tmp-scratch']);
			});

			it('Then it connects with the new connect token', () => {
				const calls = backend.calls.filter((made) => made.command === 'sync_connect');
				expect(calls.at(-1)?.args.token).toBe('ocs_connect_fresh');
			});

			it('Then the service takes it', () => {
				expect(screen.queryByRole('alert')).toBeNull();
			});

			it('Then focus is on the Sync heading', () => {
				expect(document.activeElement?.id).toBe('sync-title');
			});
		});
	});

	describe('When Cancel is pressed', () => {
		beforeEach(async () => {
			await user.click(screen.getByRole('button', { name: 'Cancel' }));
			await settle();
		});

		it('Then the refusal goes', () => {
			expect(screen.queryByRole('button', { name: 'Abandon the delete…' })).toBeNull();
		});

		it('Then the connect token field is empty, since the service took the token', () => {
			expect((screen.getByLabelText('Connect token') as HTMLInputElement).value).toBe('');
		});
	});
});

describe('Given a disconnect refused because a delete waits unsent', () => {
	let backend: Backend;
	const user = userEvent.setup();

	beforeEach(async () => {
		backend = mockBackend({
			sync_status: () => live(),
			sync_disconnect: ({ abandon_deletes }) => {
				if ((abandon_deletes as string[]).length === 0) throw leaveRefusal;
				return notConnected;
			}
		});
		await show();
		await user.click(screen.getByRole('button', { name: 'Disconnect' }));
		await settle();
		await user.click(screen.getByRole('button', { name: 'Abandon the delete…' }));
		await settle();
		await user.type(screen.getByRole('textbox', { name: /Type tmp-scratch/ }), 'tmp-scratch');
		await user.click(screen.getByRole('button', { name: 'Abandon and disconnect' }));
		await settle();
	});

	afterEach(() => clearMocks());

	it("Then it disconnects abandoning that workspace's delete", () => {
		const calls = backend.calls.filter((made) => made.command === 'sync_disconnect');
		expect(calls.at(-1)?.args.abandon_deletes).toEqual(['tmp-scratch']);
	});
});

/** What the panel says connecting shares besides workspaces. */
function alsoShared() {
	const text = document.getElementById('sync-share-machine')?.textContent;
	return text?.replace(/\s+/g, ' ').trim();
}
