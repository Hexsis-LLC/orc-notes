import { render, screen, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { flushSync } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { DeletePreview, WorkspaceCard } from '$lib/api';
import { setDeleteFollower } from '$lib/api/commands';
import { clearMocks, emitDataChanged, mockBackend, type Backend } from '$lib/api/testing';
import { followDelete, forgetFollowedDeletes } from '$lib/nav/deleted';
import { toasts } from '$lib/nav/toasts.svelte';
import { settle } from '$lib/testing/entries';
import WorkspaceSettings from './WorkspaceSettings.svelte';

const card = (name: string, extra: Partial<WorkspaceCard> = {}): WorkspaceCard => ({
	name,
	repo_root: `/repos/${name}`,
	created_at: '2026-12-01T10:00:00.000Z',
	last_activity_at: null,
	open_sessions: 0,
	waiting_on_human: 0,
	reference: `orcnotes://${name}`,
	location: null,
	machines: [],
	former_names: [],
	...extra
});

const preview = (name: string, extra: Partial<DeletePreview> = {}): DeletePreview => ({
	workspace: name,
	repo_root: `/repos/${name}`,
	sessions: 2,
	open_sessions: ['lead'],
	entries: 5,
	unfinished_entries: 3,
	fog_items: 1,
	log_lines: 4,
	workspace_instructions: 2,
	shared: { service: 'https://sync.example.com', machines: ['omarchy'] },
	...extra
});

const mac = { id: 'id-mac', name: 'mac' };

/** What `workspace_delete` says it did, a clean delete unless `extra` says otherwise. */
const deletedResult = (workspace: string, extra: Record<string, unknown> = {}) => ({
	workspace,
	repo_root: null,
	record_written: true,
	record_failure: null,
	checkpointed: true,
	checkpoint_failure: null,
	left_service: false,
	...extra
});

/** This machine's scratch and orc-notes, and the Mac's homelab. */
function backend(overrides: Parameters<typeof mockBackend>[0] = {}): Backend {
	let cards = [
		card('scratch', { location: { path: '/folders/scratch', kind: 'folder' } }),
		card('orc-notes'),
		card('homelab', { machine: mac, read_only: true })
	];
	return mockBackend({
		workspaces: () => ({ workspaces: cards }),
		workspace_delete_preview: ({ workspace }) => preview(String(workspace)),
		workspace_delete: ({ workspace }) => {
			cards = cards.filter((c) => c.name !== workspace || c.read_only);
			return { deleted: deletedResult(String(workspace)), erasing: true };
		},
		...overrides
	});
}

async function show() {
	render(WorkspaceSettings);
	await settle();
	flushSync();
}

const deleteButton = (name: string) =>
	screen.getByRole('button', { name: `Delete ${name}…` }) as HTMLButtonElement;

/** Another machine's Delete…, named with its machine (review of #184, L4). */
const otherDeleteButton = (name: string, machine: string) =>
	screen.getByRole('button', { name: `Delete ${name} on ${machine}…` }) as HTMLButtonElement;

/** Opens scratch's dialog, types its name, and presses Delete workspace. */
async function deleteScratch(user: ReturnType<typeof userEvent.setup>) {
	await user.click(deleteButton('scratch'));
	await settle();
	await user.type(screen.getByRole('textbox', { name: /Type scratch/ }), 'scratch');
	await user.click(screen.getByRole('button', { name: 'Delete workspace' }));
	await settle();
}

describe("Given this machine's workspaces and the Mac's", () => {
	beforeEach(async () => {
		backend();
		await show();
	});

	afterEach(() => clearMocks());

	it("Then each row counts the workspace's sessions and entries", () => {
		const row = screen.getByText('scratch', { selector: '.label' }).closest('.row')!;
		expect(row.textContent).toContain('2 sessions · 5 entries');
	});

	it('Then a shared workspace says it is shared, after its counts', () => {
		const row = screen.getByText('scratch', { selector: '.label' }).closest('.row')!;
		expect(row.textContent!.replace(/\u00a0/g, ' ')).toContain('5 entries · Shared');
	});

	it('Then a workspace with a recorded folder shows its folder', () => {
		const row = screen.getByText('scratch', { selector: '.label' }).closest('.row')!;
		expect(row.textContent).toContain('/folders/scratch');
	});

	it('Then a workspace whose location is not recorded says so', () => {
		const row = screen.getByText('orc-notes', { selector: '.label' }).closest('.row')!;
		expect(row.textContent).toContain('Folder not recorded yet');
	});

	it("Then the Mac's workspace says it's on the Mac", () => {
		const row = screen.getByText('homelab', { selector: '.label' }).closest('.row')!;
		expect(row.textContent).toContain('On mac');
	});

	it("Then the Mac's workspace can't be deleted here", () => {
		expect(otherDeleteButton('homelab', 'mac').disabled).toBe(true);
	});

	it("Then the Mac's Delete… is described by why it can't be deleted here", () => {
		const reason = document.getElementById(
			otherDeleteButton('homelab', 'mac').getAttribute('aria-describedby')!
		);
		expect(reason?.textContent).toContain('Belongs to mac. Delete it there');
	});

	it("Then the Mac's workspace counts its sessions and entries from its copy", () => {
		const row = screen.getByText('homelab', { selector: '.label' }).closest('.row')!;
		expect(row.textContent).toContain('2 sessions · 5 entries');
	});
});

// A fresh install, where Settings opens before any CLI command has created
// the database (issue #214).
describe('Given no database yet', () => {
	beforeEach(async () => {
		backend({
			workspaces: () => {
				throw {
					code: 'DATABASE_MISSING',
					message: 'No Orc Notes database is at /data/orcnotes.db yet.',
					details: null
				};
			}
		});
		await show();
	});

	afterEach(() => clearMocks());

	it('Then it says there are no workspaces yet, not that the read failed', () => {
		expect(screen.getByText('No workspaces yet.')).toBeTruthy();
	});
});

// After `orcnotes skills ack` creates the database and before `orcnotes
// init` makes a workspace (review of #220).
describe('Given a database with no workspaces yet', () => {
	beforeEach(async () => {
		backend({ workspaces: () => ({ workspaces: [], deleted: [] }) });
		await show();
	});

	afterEach(() => clearMocks());

	it('Then it says there are no workspaces yet', () => {
		expect(screen.getByText('No workspaces yet.')).toBeTruthy();
	});
});

describe('Given a workspace the delete would refuse here', () => {
	beforeEach(async () => {
		backend({
			workspace_delete_preview: () => {
				throw {
					code: 'WORKSPACE_COPY_SOURCE',
					message: "The workspace 'scratch' is the copy source of 'notes' on mac.",
					details: null
				};
			}
		});
		await show();
	});

	afterEach(() => clearMocks());

	it('Then its Delete… is disabled', () => {
		expect(deleteButton('scratch').disabled).toBe(true);
	});

	it("Then its row says why in the CLI's words", () => {
		const row = screen.getByText('scratch', { selector: '.label' }).closest('.row')!;
		expect(row.textContent).toContain('is the copy source of');
	});
});

describe("Given a workspace's Delete… is pressed", () => {
	let calls: Backend;
	const user = userEvent.setup();

	beforeEach(async () => {
		calls = backend();
		await show();
		await user.click(deleteButton('scratch'));
		await settle();
	});

	afterEach(() => {
		clearMocks();
		localStorage.clear();
	});

	it('Then a dialog asks to delete it', () => {
		expect(screen.getByRole('dialog', { name: 'Delete scratch?' })).toBeTruthy();
	});

	it('Then the dialog says what goes', () => {
		expect(screen.getByRole('dialog').textContent).toContain('5, 3 unfinished');
	});

	it('Then focus is in the field', () => {
		expect(document.activeElement).toBe(screen.getByRole('textbox', { name: /Type scratch/ }));
	});

	it('Then Delete workspace is disabled', () => {
		expect(
			(screen.getByRole('button', { name: 'Delete workspace' }) as HTMLButtonElement).disabled
		).toBe(true);
	});

	describe('When another name is typed', () => {
		beforeEach(async () => {
			await user.type(screen.getByRole('textbox', { name: /Type scratch/ }), 'scratc');
		});

		it('Then Delete workspace stays disabled', () => {
			expect(
				(screen.getByRole('button', { name: 'Delete workspace' }) as HTMLButtonElement).disabled
			).toBe(true);
		});
	});

	describe('When Cancel is pressed', () => {
		beforeEach(async () => {
			await user.click(screen.getByRole('button', { name: 'Cancel' }));
			await settle();
		});

		it('Then the dialog closes', () => {
			expect(screen.queryByRole('dialog')).toBeNull();
		});

		it('Then nothing is deleted', () => {
			expect(calls.calls.some((made) => made.command === 'workspace_delete')).toBe(false);
		});

		it('Then focus goes back to its Delete…', () => {
			expect(document.activeElement).toBe(deleteButton('scratch'));
		});
	});

	describe('When the dialog is clicked inside its padding', () => {
		beforeEach(async () => {
			await user.click(screen.getByRole('dialog').querySelector('.content')!);
			await settle();
		});

		it('Then the dialog stays open', () => {
			expect(screen.getByRole('dialog')).toBeTruthy();
		});
	});

	describe('When the backdrop is clicked', () => {
		beforeEach(async () => {
			await user.click(screen.getByRole('dialog'));
			await settle();
		});

		it('Then the dialog closes', () => {
			expect(screen.queryByRole('dialog')).toBeNull();
		});
	});

	describe('When its name is typed and Delete workspace is pressed', () => {
		beforeEach(async () => {
			localStorage.setItem('orcnotes.view.scratch', 'map');
			localStorage.setItem('orcnotes.camera.scratch/entry/e1', '{"x":0,"y":0,"zoom":1}');
			vi.spyOn(toasts, 'show');
			await user.type(screen.getByRole('textbox', { name: /Type scratch/ }), 'scratch');
			await user.click(screen.getByRole('button', { name: 'Delete workspace' }));
			await settle();
		});

		afterEach(() => vi.restoreAllMocks());

		it('Then it deletes the workspace with the name typed', () => {
			const made = calls.calls.find((call) => call.command === 'workspace_delete');
			expect(made?.args).toEqual({ workspace: 'scratch', confirm: 'scratch' });
		});

		it('Then the dialog closes', () => {
			expect(screen.queryByRole('dialog')).toBeNull();
		});

		it('Then the row leaves the list', () => {
			expect(screen.queryByText('scratch', { selector: '.label' })).toBeNull();
		});

		it('Then focus is on the Workspaces heading', () => {
			expect(document.activeElement?.id).toBe('workspaces-title');
		});

		it('Then a toast says it was deleted and is being erased from the other machines', () => {
			expect(toasts.show).toHaveBeenCalledWith(
				'Deleted scratch. Erasing it from the other machines…'
			);
		});

		it("Then the workspace's remembered view is forgotten", () => {
			expect(localStorage.getItem('orcnotes.view.scratch')).toBeNull();
		});

		it("Then its maps' pan and zoom are forgotten", () => {
			expect(localStorage.getItem('orcnotes.camera.scratch/entry/e1')).toBeNull();
		});
	});
});

describe('Given a delete the backend refuses', () => {
	const user = userEvent.setup();

	beforeEach(async () => {
		backend({
			workspace_delete: () => {
				throw {
					code: 'SYNC_MACHINE_REMOVED',
					message: 'The admin removed this machine from the sync service.',
					details: null
				};
			}
		});
		await show();
		await user.click(deleteButton('scratch'));
		await settle();
		await user.type(screen.getByRole('textbox', { name: /Type scratch/ }), 'scratch');
		await user.click(screen.getByRole('button', { name: 'Delete workspace' }));
		await settle();
	});

	afterEach(() => clearMocks());

	it("Then the dialog shows the refusal in the CLI's words", () => {
		expect(within(screen.getByRole('dialog')).getByRole('alert').textContent).toContain(
			'The admin removed this machine'
		);
	});
});

describe('Given storage that refuses every access', () => {
	const user = userEvent.setup();

	beforeEach(async () => {
		backend();
		await show();
		vi.spyOn(Storage.prototype, 'removeItem').mockImplementation(() => {
			throw new Error('storage is unavailable');
		});
		await user.click(deleteButton('scratch'));
		await settle();
		await user.type(screen.getByRole('textbox', { name: /Type scratch/ }), 'scratch');
		await user.click(screen.getByRole('button', { name: 'Delete workspace' }));
		await settle();
	});

	afterEach(() => {
		vi.restoreAllMocks();
		clearMocks();
	});

	it('When a workspace is deleted, then the row still leaves the list', () => {
		expect(screen.queryByText('scratch', { selector: '.label' })).toBeNull();
	});
});

describe('Given a delete whose record of deletions could not be written', () => {
	const user = userEvent.setup();

	beforeEach(async () => {
		backend({
			workspace_delete: ({ workspace }) => ({
				deleted: deletedResult(String(workspace), {
					record_written: false,
					record_failure: {
						kind: 'unwritable',
						path: '/data/deleted-workspaces.json',
						reason: 'No space left on device'
					}
				}),
				erasing: false
			})
		});
		await show();
		vi.spyOn(toasts, 'show');
		await deleteScratch(user);
	});

	afterEach(() => {
		vi.restoreAllMocks();
		clearMocks();
	});

	it("When it is deleted, then an error toast says in the CLI's words that a checkout won't be told", () => {
		expect(toasts.show).toHaveBeenCalledWith(
			"Deleted scratch. The record of deletions at /data/deleted-workspaces.json couldn't be written (No space left on device), so a checkout of this workspace will be told it has no workspace rather than that you deleted it.",
			{ tone: 'error' }
		);
	});
});

describe('Given a delete whose record of deletions could not be read', () => {
	const user = userEvent.setup();

	beforeEach(async () => {
		backend({
			workspace_delete: ({ workspace }) => ({
				deleted: deletedResult(String(workspace), {
					record_written: false,
					record_failure: {
						kind: 'unreadable',
						path: '/data/deleted-workspaces.json',
						reason: 'expected value at line 1 column 1'
					}
				}),
				erasing: false
			})
		});
		await show();
		vi.spyOn(toasts, 'show');
		await deleteScratch(user);
	});

	afterEach(() => {
		vi.restoreAllMocks();
		clearMocks();
	});

	it("When it is deleted, then an error toast says in the CLI's words that the record was left as it is", () => {
		expect(toasts.show).toHaveBeenCalledWith(
			"Deleted scratch. The record of deletions at /data/deleted-workspaces.json can't be read (expected value at line 1 column 1), so it was left as it is. This delete isn't in it, and the deletions it holds are no longer reported either: a checkout of any of them is told it has no workspace rather than that you deleted it. Repair the file, or move it aside to start a new record.",
			{ tone: 'error' }
		);
	});
});

describe('Given a delete whose checkpoint failed', () => {
	const user = userEvent.setup();

	beforeEach(async () => {
		backend({
			workspace_delete: ({ workspace }) => ({
				deleted: deletedResult(String(workspace), {
					checkpointed: false,
					checkpoint_failure: 'disk I/O error'
				}),
				erasing: true
			})
		});
		await show();
		vi.spyOn(toasts, 'show');
		await deleteScratch(user);
	});

	afterEach(() => {
		vi.restoreAllMocks();
		clearMocks();
	});

	it("When it is deleted, then an error toast says in the CLI's words that the deleted data stays in the files", () => {
		expect(toasts.show).toHaveBeenCalledWith(
			"Deleted scratch. Erasing it from the other machines… The checkpoint failed (disk I/O error), so the deleted data stays in the database's files until a later checkpoint finishes.",
			{ tone: 'error' }
		);
	});
});

describe("Given the app's delete follower, and a delete the watcher reports before it returns", () => {
	const user = userEvent.setup();
	let removed = false;

	beforeEach(async () => {
		removed = false;
		setDeleteFollower(followDelete);
		forgetFollowedDeletes();
		backend({
			workspaces: () => ({
				workspaces: [card('scratch'), card('orc-notes')].filter(
					(c) => !removed || c.name !== 'scratch'
				)
			}),
			workspace_delete_preview: ({ workspace }) => {
				if (removed && workspace === 'scratch') {
					throw {
						code: 'WORKSPACE_DELETED',
						message:
							"The user deleted the workspace 'scratch' on 2026-12-11. Don't recreate it on your own: ask the user whether to start a new one.",
						details: { workspace: 'scratch', deleted_at: '2026-12-11T10:00:00.000Z' }
					};
				}
				return preview(String(workspace));
			},
			workspace_delete: async ({ workspace }) => {
				removed = true;
				await emitDataChanged();
				await settle();
				return { deleted: deletedResult(String(workspace)), erasing: true };
			}
		});
		await show();
		vi.spyOn(toasts, 'show');
		await deleteScratch(user);
	});

	afterEach(() => {
		setDeleteFollower(null);
		vi.restoreAllMocks();
		clearMocks();
	});

	it('When it is deleted, then only the delete itself says so', () => {
		expect(vi.mocked(toasts.show).mock.calls.map(([text]) => text)).toEqual([
			'Deleted scratch. Erasing it from the other machines…'
		]);
	});

	it("When it is deleted, then no row shows the refusal's words to agents", () => {
		expect(document.body.textContent).not.toContain("Don't recreate it");
	});
});

describe('Given a delete that returns only once the workspace list can no longer be read again', () => {
	const user = userEvent.setup();
	let deleting = false;

	beforeEach(async () => {
		deleting = false;
		backend({
			workspaces: () =>
				deleting ? new Promise(() => {}) : { workspaces: [card('scratch'), card('orc-notes')] },
			workspace_delete: ({ workspace }) => {
				deleting = true;
				return { deleted: deletedResult(String(workspace)), erasing: true };
			}
		});
		await show();
		await deleteScratch(user);
	});

	afterEach(() => clearMocks());

	it('When it is deleted, then its row goes as soon as the delete returns', () => {
		expect(screen.queryByText('scratch', { selector: '.label' })).toBeNull();
	});
});

describe("Given a newer read that replaces the delete's own before either lands", () => {
	const user = userEvent.setup();
	/** When the workspace made again under the deleted one's name was made. */
	const MADE_AGAIN = '2026-12-11T12:00:00.000Z';
	let deleting = false;
	let made = false;
	/** The reads since the delete, each resolved by the test. */
	const reads: ((value: { workspaces: WorkspaceCard[] }) => void)[] = [];

	beforeEach(async () => {
		deleting = false;
		made = false;
		reads.length = 0;
		backend({
			workspaces: () =>
				made
					? { workspaces: [card('scratch', { created_at: MADE_AGAIN }), card('orc-notes')] }
					: deleting
						? new Promise((resolve) => reads.push(resolve))
						: { workspaces: [card('scratch'), card('orc-notes')] },
			workspace_delete: ({ workspace }) => {
				deleting = true;
				return { deleted: deletedResult(String(workspace)), erasing: true };
			}
		});
		await show();
		await deleteScratch(user);
		await emitDataChanged();
		await settle();
		// The delete's own read lands first, replaced, so the list from
		// before the delete still shows.
		reads[0]({ workspaces: [card('orc-notes')] });
		await settle();
		flushSync();
	});

	afterEach(() => clearMocks());

	it('Then the deleted row stays out', () => {
		expect(reads.length).toBe(2);
		expect(screen.queryByText('scratch', { selector: '.label' })).toBeNull();
	});

	describe('When the newer read lands without it, and a workspace is made again under its name', () => {
		beforeEach(async () => {
			reads[1]({ workspaces: [card('orc-notes')] });
			await settle();
			made = true;
			await emitDataChanged();
			await settle();
			flushSync();
		});

		it('Then the new workspace shows', () => {
			expect(screen.getByText('scratch', { selector: '.label' })).toBeTruthy();
		});
	});
});

describe('Given a delete still running', () => {
	const user = userEvent.setup();
	let refuse: (reason: unknown) => void = () => {};

	beforeEach(async () => {
		backend({
			workspace_delete: () =>
				new Promise((_, reject) => {
					refuse = reject;
				})
		});
		await show();
		await deleteScratch(user);
	});

	afterEach(() => clearMocks());

	it('Then Cancel is disabled', () => {
		expect((screen.getByRole('button', { name: 'Cancel' }) as HTMLButtonElement).disabled).toBe(
			true
		);
	});

	it('Then Delete workspace shows it is working', () => {
		expect(screen.getByRole('button', { name: 'Delete workspace' }).getAttribute('aria-busy')).toBe(
			'true'
		);
	});

	it('When Escape is pressed, then the dialog stays open', () => {
		const escape = new Event('cancel', { cancelable: true });
		screen.getByRole('dialog').dispatchEvent(escape);
		expect(escape.defaultPrevented).toBe(true);
	});

	it('When the backdrop is clicked, then the dialog stays open', async () => {
		await user.click(screen.getByRole('dialog'));
		await settle();
		expect(screen.getByRole('dialog')).toBeTruthy();
	});

	describe('When the delete is refused', () => {
		beforeEach(async () => {
			refuse({
				code: 'SYNC_MACHINE_REMOVED',
				message: 'The admin removed this machine from the sync service.',
				details: null
			});
			await settle();
		});

		it("Then the dialog shows the refusal in the CLI's words", () => {
			expect(within(screen.getByRole('dialog')).getByRole('alert').textContent).toContain(
				'The admin removed this machine'
			);
		});

		it('Then Cancel works again', () => {
			expect((screen.getByRole('button', { name: 'Cancel' }) as HTMLButtonElement).disabled).toBe(
				false
			);
		});
	});
});
