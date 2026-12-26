import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { goto } from '$app/navigation';
import { forgetFollowedDeletes } from './deleted';
import { forgetOldLinkExplained, openReference, referenceMachine } from './open';
import { localDate } from '$lib/format/time';
import { toasts } from './toasts.svelte';

vi.mock('$app/navigation', () => ({ goto: vi.fn() }));

/** Resolves every reference to the route of its entry, as the core would. */
function mockCore({ clipboard = 'works' }: { clipboard?: 'works' | 'refuses' } = {}) {
	mockIPC((command, args) => {
		if (command === 'resolve_reference') {
			const reference = (args as { reference: string }).reference;
			return { route: `/w/${reference.slice('orcnotes://'.length)}` };
		}
		if (command === 'plugin:clipboard-manager|write_text' && clipboard === 'refuses') {
			throw 'the clipboard is unavailable';
		}
		return null;
	});
}

function toastTexts(): string[] {
	return toasts.items.map((toast) => toast.text);
}

beforeEach(() => {
	toasts.clear();
	forgetOldLinkExplained();
});

afterEach(() => {
	clearMocks();
	vi.mocked(goto).mockClear();
	toasts.clear();
});

// Stored text keeps old links for good, so the toast explains them once a
// run, not on every one (review A).
describe('Given an old link already opened in this run', () => {
	beforeEach(async () => {
		mockCore();
		await openReference('ornotes://ws/entry/e1');
		toasts.clear();
	});

	describe('When a second old link opens', () => {
		beforeEach(async () => {
			await openReference('ornotes://ws/entry/e2');
		});

		it('Then it opens the same place under orcnotes://', () => {
			expect(vi.mocked(goto).mock.calls.at(-1)?.[0]).toBe('/w/ws/entry/e2');
		});

		it('Then no new toast shows', () => {
			expect(toastTexts()).toEqual([]);
		});
	});
});

describe('Given a clipboard that refuses to be written', () => {
	beforeEach(async () => {
		mockCore({ clipboard: 'refuses' });
		await openReference('ornotes://ws/entry/e1');
	});

	describe("When the old-link toast's Copy new link is chosen", () => {
		beforeEach(async () => {
			await toasts.items.find((toast) => toast.actions.length > 0)?.actions[0].run();
		});

		it("Then an error toast says the link couldn't be copied, and why", () => {
			expect(toastTexts()).toContain("Couldn't copy the link: the clipboard is unavailable");
		});
	});
});

// It's no failure, so nothing says that it couldn't open (prune-old-work FR-017).
describe('Given a reference to an entry removed for good', () => {
	const at = '2026-01-03T20:00:00.000Z';

	it('When it is opened, then the toast says only what happened to the entry', async () => {
		mockIPC(() => {
			throw {
				code: 'ENTRY_REMOVED',
				message: 'e12 was deleted on 3 January 2026 and has been removed for good',
				details: { entry: 'e12', deleted_at: at }
			};
		});

		await openReference('orcnotes://ws/entry/e12');

		expect(toastTexts()).toEqual([
			`e12 was deleted on ${localDate(at)} and has been removed for good.`
		]);
	});
});

/**
 * This machine's ws opens, and `others` have one of the same name, each
 * opened by its machine-named reference (sync-service FR-027, FR-030). The
 * notice names every reference, as the core's does.
 */
function mockClash(others: string[]) {
	mockIPC((command, args) => {
		if (command !== 'resolve_reference') return null;
		const reference = (args as { reference: string }).reference;
		const named = reference.match(/^orcnotes:\/\/([^@/]+)@ws(.*)$/);
		if (named) return { route: `/m/id-${named[1]}/w/ws${named[2]}`, notice: null, elsewhere: [] };
		const elsewhere = others.map((name) => ({
			machine: { id: `id-${name}`, name },
			reference: `orcnotes://${name}@ws/entry/e1`
		}));
		return {
			route: '/w/ws/entry/e1',
			notice: `'ws' opened this machine's own; ${elsewhere
				.map((other) => `${other.machine.name} has one too: ${other.reference}`)
				.join('; ')}`,
			elsewhere
		};
	});
}

const labels = () => toasts.items.map((toast) => toast.actions.map((action) => action.label));

describe('Given a workspace of the same name on Omarchy', () => {
	beforeEach(async () => {
		mockClash(['Omarchy']);
		await openReference('orcnotes://ws/entry/e1');
	});

	describe('When the reference without a machine opens', () => {
		it("Then the notice offers to open Omarchy's", () => {
			expect(labels()).toEqual([["Open Omarchy's"]]);
		});
	});

	// Review round 3 of #139: opening it again replaces the notice.
	describe('When the same reference opens four more times', () => {
		beforeEach(async () => {
			for (let i = 0; i < 4; i++) await openReference('orcnotes://ws/entry/e1');
		});

		it('Then one notice shows', () => {
			expect(labels()).toEqual([["Open Omarchy's"]]);
		});
	});

	describe("When the notice's action is chosen", () => {
		beforeEach(async () => {
			await toasts.items[0].actions[0].run();
		});

		it("Then Omarchy's entry opens under its routes", () => {
			expect(vi.mocked(goto).mock.calls.at(-1)?.[0]).toBe('/m/id-Omarchy/w/ws/entry/e1');
		});
	});
});

// Review round 2 of #139, L1: one toast gives every machine's reference,
// with an action for each, and nothing later pushes it out.
describe('Given workspaces of the same name on Omarchy, the Build box, and the Pi', () => {
	const machines = ['Omarchy', 'Build box', 'Pi'];

	beforeEach(async () => {
		mockClash(machines);
		await openReference('orcnotes://ws/entry/e1');
	});

	describe('When the reference without a machine opens', () => {
		it("Then one toast offers to open each machine's", () => {
			expect(labels()).toEqual([machines.map((name) => `Open ${name}'s`)]);
		});

		it("Then the toast gives every machine's reference", () => {
			expect(
				machines.every((name) => toasts.items[0].text.includes(`orcnotes://${name}@ws/entry/e1`))
			).toBe(true);
		});
	});

	describe('When two more toasts show', () => {
		beforeEach(() => {
			toasts.show('Link copied');
			toasts.show('Link copied');
		});

		it('Then the notice still shows', () => {
			expect(labels()[0]).toEqual(machines.map((name) => `Open ${name}'s`));
		});
	});
});

describe('Given an old link to a workspace of the same name on Omarchy and the Build box', () => {
	beforeEach(async () => {
		mockClash(['Omarchy', 'Build box']);
		await openReference('ornotes://ws/entry/e1');
		toasts.show('Link copied');
	});

	describe('When it opens and another toast follows', () => {
		it('Then both the notice and the old-link toast keep their actions', () => {
			expect(labels().filter((actions) => actions.length > 0)).toEqual([
				["Open Omarchy's", "Open Build box's"],
				['Copy new link']
			]);
		});
	});
});

// A link in another machine's text opens there (issue #325).
describe("Given an old link without a machine in Omarchy's text", () => {
	beforeEach(() => {
		mockIPC((command, args) => {
			if (command !== 'resolve_reference') return null;
			const { reference, written_on } = args as { reference: string; written_on?: string };
			const machine = written_on ? `/m/${written_on}` : '';
			return { route: `${machine}/w/${reference.slice('orcnotes://'.length)}` };
		});
	});

	it('When it is followed, then it opens on Omarchy', async () => {
		await openReference('ornotes://ws/entry/e1', 'id-omarchy');

		expect(vi.mocked(goto).mock.calls.at(-1)?.[0]).toBe('/m/id-omarchy/w/ws/entry/e1');
	});
});

/**
 * The core, refusing `deleted` as a deleted workspace's reference and
 * resolving any other, so a test of the refusal can't pass on another form.
 */
function mockDeleted(deleted: string) {
	mockIPC((command, args) => {
		if (command === 'resolve_reference') {
			const reference = (args as { reference: string }).reference;
			if (reference !== deleted) return { route: '/w/elsewhere' };
			throw {
				code: 'WORKSPACE_DELETED',
				message: "The user deleted the workspace 'scratch' on 2026-12-08. Don't recreate it.",
				details: { workspace: 'scratch', deleted_at: '2026-12-08T10:00:00.000Z' }
			};
		}
		return null;
	});
}

for (const reference of ['orcnotes://scratch', 'orcnotes://mac@scratch']) {
	describe(`Given ${reference} names a deleted workspace`, () => {
		let opened: Awaited<ReturnType<typeof openReference>>;

		beforeEach(async () => {
			mockDeleted(reference);
			opened = await openReference(reference);
		});

		afterEach(() => forgetFollowedDeletes());

		it('When it opens, then the app goes to the workspace list', () => {
			expect(vi.mocked(goto).mock.calls.at(-1)?.[0]).toBe('/');
		});

		it('When it opens, then the one toast says the workspace was deleted', () => {
			expect(toastTexts()).toEqual(['The workspace scratch was deleted']);
		});

		it('When it opens, then the field shows no error', () => {
			expect(opened.ok).toBe(true);
		});

		// The toaster replaces a toast shown again, so the first goes first.
		describe('When its toast has gone and it opens again', () => {
			beforeEach(async () => {
				toasts.clear();
				await openReference(reference);
			});

			it('Then a toast says it was deleted again', () => {
				expect(toastTexts()).toEqual(['The workspace scratch was deleted']);
			});
		});
	});
}

describe('Given references with and without a machine', () => {
	it('When their machine is read, then only the qualified one names it', () => {
		expect(
			['orcnotes://mac@scratch/entry/e1', 'orcnotes://scratch', 'orcnotes://scratch?q=a@b'].map(
				referenceMachine
			)
		).toEqual(['mac', null, null]);
	});
});
