import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { api, commandNames } from './commands';
import { ApiError } from './errors';
import { clearMocks, mockBackend, type Backend } from './testing';

describe('Given the command list', () => {
	// Pinned on purpose: these are every command the app's backend registers,
	// and the Rust side pins the same list. Adding one needs review against
	// the read-only boundary (ADR 0007), not just an extra line here.
	it('Then it is exactly the commands the contract names', () => {
		expect([...commandNames]).toEqual([
			'database_status',
			'workspaces',
			'waiting_on_you',
			'workspace',
			'entries',
			'map',
			'entry',
			'human_note',
			'history',
			'version',
			'compare',
			'activity',
			'session_log',
			'session_overview',
			'harnesses',
			'machine_instructions',
			'workspace_instructions',
			'build_reference',
			'resolve_reference',
			'setup_prompt',
			'app_versions',
			'skill_install',
			'skill_update',
			'skill_remove',
			'update_status',
			'set_update_check',
			'check_for_updates',
			'install_update',
			'restart_app',
			'reveal_data_folder',
			'data_move_record',
			'platform',
			'quit_app',
			'sync_status',
			'sync_connect',
			'sync_disconnect',
			'other_machines',
			'sync_now',
			'workspace_delete_preview',
			'workspace_delete',
			'close_behaviour',
			'set_close_behaviour',
			'answer_close'
		]);
	});
});

describe('Given a backend', () => {
	let backend: Backend;

	afterEach(() => clearMocks());

	describe('When the session log is read with a cursor', () => {
		beforeEach(async () => {
			backend = mockBackend({ session_log: () => ({ lines: [], next_before: null }) });
			await api.sessionLog('orc-notes', 'orchestrator', 42);
		});

		it('Then the command gets the workspace, session, and cursor', () => {
			expect(backend.calls[0]).toEqual({
				command: 'session_log',
				args: { workspace: 'orc-notes', session: 'orchestrator', before: 42 }
			});
		});
	});

	describe("When another machine's entry is read by its key", () => {
		beforeEach(async () => {
			backend = mockBackend({ entry: () => ({}) });
			await api.entry('ai-share@mac-id', 'e12');
		});

		it('Then the command gets the workspace and the machine apart', () => {
			expect(backend.calls[0]).toEqual({
				command: 'entry',
				args: { workspace: 'ai-share', machine: 'mac-id', entry: 'e12' }
			});
		});
	});

	describe("When a reference to another machine's entry is built", () => {
		beforeEach(async () => {
			backend = mockBackend({ build_reference: () => ({ reference: '' }) });
			await api.buildReference({ kind: 'entry', workspace: 'ai-share@mac-id', entry: 'e12' });
		});

		it('Then the command gets the target by name and the machine', () => {
			expect(backend.calls[0]).toEqual({
				command: 'build_reference',
				args: {
					target: { kind: 'entry', workspace: 'ai-share', entry: 'e12' },
					machine: 'mac-id'
				}
			});
		});
	});

	describe('When a command fails with the core error shape', () => {
		let failure: unknown;

		beforeEach(async () => {
			mockBackend({
				entry: () => {
					throw { code: 'ENTRY_NOT_FOUND', message: 'No entry e9.', details: { entry: 'e9' } };
				}
			});
			failure = await api.entry('orc-notes', 'e9').catch((reason: unknown) => reason);
		});

		it('Then it rejects with an ApiError', () => {
			expect(failure).toBeInstanceOf(ApiError);
		});

		it('Then the error keeps the core code', () => {
			expect((failure as ApiError).code).toBe('ENTRY_NOT_FOUND');
		});

		it('Then the error keeps the details', () => {
			expect((failure as ApiError).details).toEqual({ entry: 'e9' });
		});
	});
});

describe('Given a backend for the delete commands', () => {
	let backend: Backend;

	beforeEach(() => {
		backend = mockBackend({
			workspace_delete_preview: () => null,
			workspace_delete: () => null,
			sync_disconnect: () => null
		});
	});

	afterEach(() => clearMocks());

	describe("When a workspace's delete is previewed", () => {
		beforeEach(async () => {
			await api.workspaceDeletePreview('scratch');
		});

		it('Then the command gets the workspace', () => {
			expect(backend.calls[0]).toEqual({
				command: 'workspace_delete_preview',
				args: { workspace: 'scratch' }
			});
		});
	});

	describe('When a workspace is deleted with the name typed', () => {
		beforeEach(async () => {
			await api.workspaceDelete('scratch', 'scratch');
		});

		it('Then the command gets the workspace and the confirmation', () => {
			expect(backend.calls[0]).toEqual({
				command: 'workspace_delete',
				args: { workspace: 'scratch', confirm: 'scratch' }
			});
		});
	});

	describe('When the machine disconnects abandoning a delete', () => {
		beforeEach(async () => {
			await api.syncDisconnect('Leaving.', ['scratch']);
		});

		it('Then the command gets the workspaces abandoned', () => {
			expect(backend.calls[0].args).toEqual({ reason: 'Leaving.', abandon_deletes: ['scratch'] });
		});
	});

	describe('When the machine disconnects abandoning nothing', () => {
		beforeEach(async () => {
			await api.syncDisconnect('Leaving.');
		});

		it('Then the command abandons no delete', () => {
			expect(backend.calls[0].args.abandon_deletes).toEqual([]);
		});
	});
});
