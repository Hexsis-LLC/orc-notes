// Test utilities: a mocked backend for front-end tests (Tauri's IPC mocked,
// never the real backend). Use mockBackend in a beforeEach and clearMocks in
// an afterEach.
import { emit } from '@tauri-apps/api/event';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import type { CommandName } from './commands';

export type Handlers = Partial<Record<CommandName, (args: Record<string, unknown>) => unknown>>;

export type Backend = {
	/** Every command called, in order, with its arguments. */
	calls: { command: string; args: Record<string, unknown> }[];
	/** Every text written to the clipboard, in order. */
	clipboard: string[];
	/** Replaces the handlers, keeping the recorded calls. */
	set(handlers: Handlers): void;
};

export function mockBackend(handlers: Handlers): Backend {
	let current = handlers;
	const backend: Backend = {
		calls: [],
		clipboard: [],
		set(next) {
			current = next;
		}
	};
	mockIPC(
		(command, payload) => {
			const args = (payload ?? {}) as Record<string, unknown>;
			if (command === 'plugin:clipboard-manager|write_text') {
				backend.clipboard.push(String(args.text));
				return null;
			}
			backend.calls.push({ command, args });
			if (command === 'plugin:opener|open_url') return null;
			const handler = current[command as CommandName];
			if (!handler) {
				throw { code: 'UNMOCKED', message: `no mock for ${command}`, details: null };
			}
			return handler(args);
		},
		{ shouldMockEvents: true }
	);
	return backend;
}

/** Emits data-changed, as the backend's watcher does after a commit. */
export function emitDataChanged(): Promise<void> {
	return emit('data-changed');
}

/** Emits refresh, as the app menu's Refresh (Cmd+R) does. */
export function emitMenuRefresh(): Promise<void> {
	return emit('refresh');
}

export { clearMocks };
