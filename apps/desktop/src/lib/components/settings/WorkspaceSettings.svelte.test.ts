import { render, screen, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { flushSync } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { DeletePreview, WorkspaceCard } from '$lib/api';
import { clearMocks, mockBackend, type Backend } from '$lib/api/testing';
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
			return {
				deleted: { workspace, repo_root: null, checkpointed: true, left_service: false },
				erasing: true
			};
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
		expect(deleteButton('homelab').disabled).toBe(true);
	});

	it("Then the Mac's Delete… is described by why it can't be deleted here", () => {
		const reason = document.getElementById(
			deleteButton('homelab').getAttribute('aria-describedby')!
		);
		expect(reason?.textContent).toContain('Belongs to mac. Delete it there');
	});

	it("Then the Mac's workspace counts its sessions and entries from its copy", () => {
		const row = screen.getByText('homelab', { selector: '.label' }).closest('.row')!;
		expect(row.textContent).toContain('2 sessions · 5 entries');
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
