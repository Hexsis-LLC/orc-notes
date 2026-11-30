// Getting to a place and back (FR-033 to FR-035): following a place's link,
// the back stack, returning to the place with focus, a highlight, and an
// announcement, with and without reduced motion, and the back keys.
import { fireEvent } from '@testing-library/svelte';
import { flushSync } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { goto } from '$app/navigation';
import { live, type LiveQuery } from '$lib/api/live.svelte';
import { clearMocks, mockBackend } from '$lib/api/testing';
import { announcements } from './announce.svelte';
import { currentView } from './current.svelte';
import { journey } from './journey.svelte';
import { addressOf, trail } from './places';

vi.mock('$app/navigation', () => ({ goto: vi.fn(() => Promise.resolve()) }));

const key = 'orc-notes/e12';
const label = 'e12, Pick a design';

/** The screen the pages change in, and e12's item on Waiting on you. */
function waitingPage() {
	document.body.innerHTML = `
		<div data-screen>
			<ol>
				<li data-place="${key}" data-place-label="${label}">
					<a href="/w/orc-notes/entry/e12" data-via="/w/orc-notes/map?focus=e12">Pick a design</a>
				</li>
			</ol>
		</div>`;
	return {
		item: document.querySelector<HTMLElement>('[data-place]')!,
		link: document.querySelector<HTMLAnchorElement>('a')!
	};
}

/** Pretends the webview prefers reduced motion, or not, and can animate. */
function motion(reduce: boolean) {
	window.matchMedia = ((query: string) => ({
		matches: reduce && query.includes('reduce'),
		media: query
	})) as unknown as typeof window.matchMedia;
	const animate = vi.fn(() => ({ finished: Promise.resolve() }) as unknown as Animation);
	Element.prototype.animate = animate as unknown as Element['animate'];
	return animate;
}

/** Back arrives at the page a place was opened from. */
async function comeBack() {
	announcements.message = '';
	journey.navigating({ type: 'popstate', to: { url: new URL(location.href) } as never });
	journey.arrived({ type: 'popstate' });
	await vi.waitFor(() => expect(announcements.message).not.toBe(''));
}

beforeEach(() => {
	trail.clear();
	vi.mocked(goto).mockClear();
	document.addEventListener('click', journey.follow, true);
});

afterEach(() => {
	document.removeEventListener('click', journey.follow, true);
	document.body.innerHTML = '';
	Reflect.deleteProperty(window, 'matchMedia');
	Reflect.deleteProperty(Element.prototype, 'animate');
});

describe("Given e12's item on Waiting on you", () => {
	beforeEach(() => {
		motion(false);
	});

	describe('When it is clicked', () => {
		beforeEach(async () => {
			await fireEvent.click(waitingPage().link);
			await vi.waitFor(() => expect(goto).toHaveBeenCalledTimes(2));
		});

		it("Then it opens e12's place on the map, and then e12 over it", () => {
			expect(vi.mocked(goto).mock.calls.map(([to]) => to)).toEqual([
				'/w/orc-notes/map?focus=e12',
				'/w/orc-notes/entry/e12'
			]);
		});

		it('Then Back returns to e12 once from each page it went through', () => {
			const here = addressOf(location);

			expect([trail.returnTo(here)?.key, trail.returnTo(here)?.key]).toEqual([key, key]);
		});
	});
});

describe("Given e12 opened from its item, and Back to the item's page", () => {
	let item: HTMLElement;
	let link: HTMLAnchorElement;
	let animate: ReturnType<typeof motion>;

	describe('When motion is not reduced', () => {
		beforeEach(async () => {
			animate = motion(false);
			({ item, link } = waitingPage());
			trail.left(addressOf(location), key, label);
			await comeBack();
		});

		it('Then the page shrinks into the item', () => {
			expect(animate).toHaveBeenCalled();
		});

		it('Then the item is highlighted', () => {
			expect(item.hasAttribute('data-returned')).toBe(true);
		});

		it("Then the item's link has focus", () => {
			expect(document.activeElement).toBe(link);
		});

		it('Then "Back to e12, Pick a design" is announced', () => {
			expect(announcements.message).toBe('Back to e12, Pick a design');
		});
	});

	describe('When motion is reduced', () => {
		beforeEach(async () => {
			animate = motion(true);
			({ item, link } = waitingPage());
			trail.left(addressOf(location), key, label);
			await comeBack();
		});

		it('Then nothing animates', () => {
			expect(animate).not.toHaveBeenCalled();
		});

		it('Then the item is still highlighted', () => {
			expect(item.hasAttribute('data-returned')).toBe(true);
		});

		it("Then the item's link still has focus", () => {
			expect(document.activeElement).toBe(link);
		});
	});
});

describe('Given e12 opened from its item, and Back to a page that no longer holds it', () => {
	let took: number;

	beforeEach(async () => {
		motion(false);
		document.body.innerHTML = `<div data-screen><p>Nothing waits on you.</p></div>`;
		trail.left(addressOf(location), key, label);
		const start = performance.now();
		await comeBack();
		took = performance.now() - start;
	});

	it('Then the page left behind goes at once, without waiting for the place', () => {
		expect([document.querySelectorAll('[inert]').length, took < 500]).toEqual([0, true]);
	});

	it("Then it announces that e12 isn't on this page", () => {
		expect(announcements.message).toBe("e12, Pick a design isn't on this page");
	});
});

describe('Given e12 opened from a reused page, whose next read will be held back', () => {
	let stop: () => void;
	let query: LiveQuery<string>;
	let release = () => {};

	beforeEach(async () => {
		motion(false);
		mockBackend({});
		// The page is reused, still showing what it read for another view.
		document.body.innerHTML = `<div data-screen><ol></ol></div>`;
		let reads = 0;
		stop = $effect.root(() => {
			query = live(() => {
				reads += 1;
				if (reads === 1) return Promise.resolve('other view');
				return new Promise<string>((resolve) => (release = () => resolve('this view')));
			});
		});
		flushSync();
		await new Promise((resolve) => setTimeout(resolve, 0));
		trail.left(addressOf(location), key, label);
	});

	afterEach(async () => {
		stop();
		await new Promise((resolve) => setTimeout(resolve, 0));
		clearMocks();
	});

	describe('When Back reads the page again, slower than a few frames, and the read arrives with the place', () => {
		beforeEach(async () => {
			void query.refetch();
			const back = comeBack();
			await new Promise((resolve) => setTimeout(resolve, 150));
			document.querySelector('ol')!.innerHTML =
				`<li data-place="${key}" data-place-label="${label}"><a href="/w/orc-notes/entry/e12">Pick a design</a></li>`;
			release();
			await back;
		});

		it('Then the place is highlighted and "Back to e12, Pick a design" is announced', () => {
			expect([
				document.querySelector('[data-place]')!.hasAttribute('data-returned'),
				announcements.message
			]).toEqual([true, 'Back to e12, Pick a design']);
		});
	});
});

describe('Given a page reached by a link from the first page the app showed', () => {
	let back: ReturnType<typeof vi.spyOn>;

	beforeEach(() => {
		back = vi.spyOn(history, 'back').mockImplementation(() => {});
		history.replaceState({ 'sveltekit:history': 3 }, '');
		journey.arrived({ type: 'enter' });
		history.replaceState({ 'sveltekit:history': 4 }, '');
		journey.arrived({ type: 'link' });
	});

	afterEach(() => back.mockRestore());

	describe('When Cmd+[ is pressed', () => {
		beforeEach(() => {
			journey.keydown(new KeyboardEvent('keydown', { key: '[', metaKey: true }), {
				onEntry: false
			});
		});

		it('Then the app goes back', () => {
			expect(back).toHaveBeenCalledOnce();
		});
	});

	describe("When Esc is pressed on an entry's page", () => {
		beforeEach(() => {
			journey.keydown(new KeyboardEvent('keydown', { key: 'Escape' }), { onEntry: true });
		});

		it('Then the app goes back', () => {
			expect(back).toHaveBeenCalledOnce();
		});
	});

	describe("When Esc is pressed on an entry's page while a menu is open", () => {
		beforeEach(() => {
			document.body.innerHTML = '<button aria-expanded="true">Sessions</button>';
			journey.keydown(new KeyboardEvent('keydown', { key: 'Escape' }), { onEntry: true });
		});

		it('Then the menu closes instead, and the app stays', () => {
			expect(back).not.toHaveBeenCalled();
		});
	});

	describe('When Esc is pressed on a page that is not an entry', () => {
		beforeEach(() => {
			journey.keydown(new KeyboardEvent('keydown', { key: 'Escape' }), { onEntry: false });
		});

		it('Then the app stays', () => {
			expect(back).not.toHaveBeenCalled();
		});
	});
});

describe('Given the first page the app showed', () => {
	let back: ReturnType<typeof vi.spyOn>;

	beforeEach(() => {
		back = vi.spyOn(history, 'back').mockImplementation(() => {});
		history.replaceState({ 'sveltekit:history': 7 }, '');
		journey.arrived({ type: 'enter' });
		journey.back();
	});

	afterEach(() => back.mockRestore());

	it('When Back is asked for, then the app stays, with nowhere to go back to', () => {
		expect([journey.depth, back.mock.calls.length]).toEqual([0, 0]);
	});
});

/** Arrives at history index `index` by `type`. */
function arriveAt(index: number, type: 'enter' | 'link' | 'goto' | 'popstate') {
	history.replaceState({ 'sveltekit:history': index }, '');
	journey.arrived({ type });
}

describe('Given two pages visited, then Back to the first', () => {
	beforeEach(() => {
		arriveAt(3, 'enter');
		arriveAt(4, 'link');
		arriveAt(3, 'popstate');
	});

	it('When the toolbar renders, then Forward is available and Back is not', () => {
		expect([journey.canForward, journey.depth]).toEqual([true, 0]);
	});

	describe('When a filter replaces the page', () => {
		beforeEach(() => arriveAt(3, 'goto'));

		it('Then Forward is still available', () => {
			expect(journey.canForward).toBe(true);
		});
	});

	describe('When a link opens another page', () => {
		beforeEach(() => arriveAt(4, 'link'));

		it('Then Forward is gone, and Back is available', () => {
			expect([journey.canForward, journey.depth]).toEqual([false, 1]);
		});
	});
});

/** Leaves the page named by `crumbs`, as SvelteKit's onNavigate does before a page changes. */
function leave(crumbs: { label: string; id?: string }[]) {
	currentView.crumbs = crumbs;
	journey.navigating({ type: 'link', to: { url: new URL(location.href) } as never });
}

describe('Given the list, then e4 opened from it', () => {
	beforeEach(() => {
		arriveAt(3, 'enter');
		leave([{ label: 'orc-notes' }, { label: 'List' }]);
		arriveAt(4, 'link');
	});

	it('When the toolbar renders, then Back names the list', () => {
		expect(journey.backLabel).toBe('orc-notes · List');
	});

	describe('When Back returns to the list', () => {
		beforeEach(() => {
			leave([{ label: 'orc-notes' }, { id: 'e4', label: 'Desktop app track' }]);
			arriveAt(3, 'popstate');
		});

		it('Then Forward names e4', () => {
			expect(journey.forwardLabel).toBe('e4 · Desktop app track');
		});
	});
});
