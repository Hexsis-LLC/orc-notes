// Scroll positions per page in the history (FR-038): going back puts each
// scrolled box on the page where it was, such as the list's, once the page
// has drawn enough to scroll that far.

import { WAIT_FOR_PLACE } from './places';

/** A scrolled box, found again by its child indices from the screen. */
export type Scroll = { path: number[]; top: number; left: number };

function pathOf(element: Element, root: Element): number[] {
	const path: number[] = [];
	let node: Element | null = element;
	while (node && node !== root) {
		const parent: Element | null = node.parentElement;
		if (!parent) return [];
		path.unshift([...parent.children].indexOf(node));
		node = parent;
	}
	return path;
}

function at(root: Element, path: number[]): Element | null {
	let node: Element | null = root;
	for (const index of path) node = node?.children[index] ?? null;
	return node;
}

/** Every box under `root` that's scrolled from its start. */
export function saveScrolls(root: Element): Scroll[] {
	return [...root.querySelectorAll('*')]
		.filter((element) => element.scrollTop > 0 || element.scrollLeft > 0)
		.map((element) => ({
			path: pathOf(element, root),
			top: element.scrollTop,
			left: element.scrollLeft
		}));
}

/**
 * Puts each box back where it was, waiting up to `within` ms for the page to
 * draw a box tall enough to scroll that far.
 */
export function restoreScrolls(
	root: () => Element | null,
	scrolls: Scroll[],
	within = WAIT_FOR_PLACE
): Promise<void> {
	if (scrolls.length === 0) return Promise.resolve();
	const start = Date.now();
	const pending = new Set(scrolls);
	return new Promise((resolve) => {
		const step = () => {
			const screen = root();
			for (const scroll of [...pending]) {
				const box = screen ? at(screen, scroll.path) : null;
				if (!box || box.scrollHeight - box.clientHeight < scroll.top) continue;
				box.scrollTop = scroll.top;
				box.scrollLeft = scroll.left;
				pending.delete(scroll);
			}
			if (pending.size === 0 || Date.now() - start >= within) resolve();
			else setTimeout(step, 16);
		};
		step();
	});
}
