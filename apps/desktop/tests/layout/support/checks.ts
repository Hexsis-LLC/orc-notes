// The layout checks every view must pass at every width: nothing scrolls the
// whole page, nothing sticks out of the window or the box that holds it, and
// no two pieces of text or controls overlap. They read the page's geometry,
// never pixels, so they hold in any engine and theme.
import type { Page } from '@playwright/test';

/**
 * Boxes that scroll sideways or hold things past their edges on purpose:
 * Kanban's board, code and command blocks, Markdown tables, line diffs, and
 * the map's canvas, whose cards the camera moves anywhere.
 */
export const intendedScrollBoxes = ['.board', 'pre', '.md .table', '.diff', '.canvas'];

/** Every way the page at its current size breaks the layout rules, in words. */
export function layoutProblems(page: Page): Promise<string[]> {
	return page.evaluate(findProblems, intendedScrollBoxes);
}

/** Runs in the page, so it uses nothing from outside its own body. */
function findProblems(scrollBoxes: string[]): string[] {
	const tolerance = 1;
	const problems: string[] = [];
	const width = window.innerWidth;
	const height = window.innerHeight;

	const describe = (element: Element): string => {
		const classes = [...element.classList].slice(0, 2).join('.');
		const text = (element.textContent ?? '').replace(/\s+/g, ' ').trim().slice(0, 32);
		return `${element.tagName.toLowerCase()}${classes ? `.${classes}` : ''}${text ? ` "${text}"` : ''}`;
	};
	const scrollBox = (element: Element) => scrollBoxes.some((s) => element.matches(s));
	const insideScrollBox = (element: Element) =>
		scrollBoxes.some((s) => element.closest(s) !== null);

	const page = document.scrollingElement ?? document.documentElement;
	if (page.scrollWidth > width) problems.push(`the page scrolls sideways (${page.scrollWidth} px)`);
	if (page.scrollHeight > height) problems.push(`the page scrolls down (${page.scrollHeight} px)`);

	const all = [...document.body.querySelectorAll('*')];

	// A box of our own that scrolls sideways, other than the intended ones.
	for (const element of all) {
		const style = getComputedStyle(element);
		if (!['auto', 'scroll'].includes(style.overflowX) || scrollBox(element)) continue;
		if (element.scrollWidth > element.clientWidth + tolerance)
			problems.push(`${describe(element)} scrolls sideways`);
	}

	// Shown to the eye: a transparent control laid over its own label, such
	// as the filter bar's selects, isn't, though it takes the clicks.
	const shown = (element: Element): boolean => {
		if (!element.checkVisibility({ opacityProperty: true, visibilityProperty: true })) return false;
		// Clipped away, as `.visually-hidden` text is, for assistive technology only.
		for (let clip: Element | null = element; clip; clip = clip.parentElement)
			if (getComputedStyle(clip).clipPath !== 'none') return false;
		const box = element.getBoundingClientRect();
		return box.width > 1 && box.height > 1;
	};
	const hasOwnText = (element: Element) =>
		[...element.childNodes].some(
			(node) => node.nodeType === Node.TEXT_NODE && (node.textContent ?? '').trim() !== ''
		);
	const isControl = (element: Element) =>
		element.matches('a[href], button, input, select, textarea, [role="switch"]');

	// The things a person reads or presses.
	const items = all.filter(
		(element) =>
			(isControl(element) || hasOwnText(element)) &&
			!element.closest('.visually-hidden, [inert], .canvas') &&
			shown(element)
	);

	type Box = { left: number; top: number; right: number; bottom: number };
	// Each item's visible part, and the boxes of its lines, so text that
	// wraps beside another piece of text isn't taken for one block.
	const visible = new Map<Element, { clip: Box; lines: DOMRect[] }>();

	for (const element of items) {
		const rect = element.getBoundingClientRect();
		let box: Box = { left: rect.left, top: rect.top, right: rect.right, bottom: rect.bottom };

		// Text cut off inside its own box, other than by an ellipsis.
		const style = getComputedStyle(element);
		if (
			style.overflowX === 'hidden' &&
			style.textOverflow !== 'ellipsis' &&
			element.scrollWidth > element.clientWidth + tolerance
		)
			problems.push(`${describe(element)} is cut off inside itself`);

		// Cut off by a box that hides what's past its edges. A box that scrolls
		// clips only sideways for this check: below its fold is fine.
		let scrolled = false;
		let sideways = false;
		for (let parent = element.parentElement; parent; parent = parent.parentElement) {
			const parentStyle = getComputedStyle(parent);
			const edge = parent.getBoundingClientRect();
			const clipsX = parentStyle.overflowX !== 'visible';
			const clipsY = parentStyle.overflowY !== 'visible';
			if (scrollBox(parent) && clipsX) sideways = true;
			// Text an ancestor truncates with an ellipsis is cut on purpose; the
			// ancestor is checked as an item itself.
			if (clipsX && parentStyle.textOverflow === 'ellipsis') sideways = true;
			if (clipsX && !sideways) {
				if (rect.left < edge.left - tolerance || rect.right > edge.right + tolerance)
					problems.push(`${describe(element)} sticks out of ${describe(parent).split(' ')[0]}`);
			}
			if (clipsY && !scrolled && ['hidden', 'clip'].includes(parentStyle.overflowY)) {
				if (rect.top < edge.top - tolerance || rect.bottom > edge.bottom + tolerance)
					problems.push(`${describe(element)} is cut off by ${describe(parent).split(' ')[0]}`);
			}
			if (['auto', 'scroll'].includes(parentStyle.overflowY)) scrolled = true;
			if (clipsX || clipsY)
				box = {
					left: Math.max(box.left, clipsX ? edge.left : -Infinity),
					top: Math.max(box.top, clipsY ? edge.top : -Infinity),
					right: Math.min(box.right, clipsX ? edge.right : Infinity),
					bottom: Math.min(box.bottom, clipsY ? edge.bottom : Infinity)
				};
		}

		// An empty field whose placeholder doesn't fit, so it reads cut off.
		if (
			element instanceof HTMLInputElement &&
			element.value === '' &&
			element.placeholder !== '' &&
			placeholderWidth(element) > element.clientWidth + tolerance
		)
			problems.push(`${describe(element)}'s placeholder "${element.placeholder}" is cut off`);

		// Outside the window, unless a box that scrolls sideways holds it.
		if (!sideways && !insideScrollBox(element)) {
			if (rect.left < -tolerance || rect.right > width + tolerance)
				problems.push(`${describe(element)} sticks out of the window`);
		}

		box = {
			left: Math.max(box.left, 0),
			top: Math.max(box.top, 0),
			right: Math.min(box.right, width),
			bottom: Math.min(box.bottom, height)
		};
		if (box.right - box.left > tolerance && box.bottom - box.top > tolerance)
			visible.set(element, { clip: box, lines: [...element.getClientRects()] });
	}

	// Two things drawn over each other. A thing and what it holds don't count.
	const clipped = (line: DOMRect, clip: Box): Box => ({
		left: Math.max(line.left, clip.left),
		top: Math.max(line.top, clip.top),
		right: Math.min(line.right, clip.right),
		bottom: Math.min(line.bottom, clip.bottom)
	});
	const meet = (a: Box, b: Box) =>
		Math.min(a.right, b.right) - Math.max(a.left, b.left) > tolerance &&
		Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top) > tolerance;
	const shownItems = [...visible.entries()].map(
		([element, { clip, lines }]) => [element, lines.map((line) => clipped(line, clip))] as const
	);
	for (let i = 0; i < shownItems.length; i++) {
		const [a, linesA] = shownItems[i];
		for (let j = i + 1; j < shownItems.length; j++) {
			const [b, linesB] = shownItems[j];
			if (a.contains(b) || b.contains(a)) continue;
			if (linesA.some((lineA) => linesB.some((lineB) => meet(lineA, lineB))))
				problems.push(`${describe(a)} overlaps ${describe(b)}`);
		}
	}

	return [...new Set(problems)];

	/** How wide the field's placeholder draws, in its own font, plus its padding. */
	function placeholderWidth(input: HTMLInputElement): number {
		const style = getComputedStyle(input, '::placeholder');
		const context = document.createElement('canvas').getContext('2d');
		if (!context) return 0;
		context.font = `${style.fontWeight} ${style.fontSize} ${style.fontFamily}`;
		const own = getComputedStyle(input);
		return (
			context.measureText(input.placeholder).width +
			parseFloat(own.paddingLeft) +
			parseFloat(own.paddingRight)
		);
	}
}

/**
 * Resizes the window to each width in turn and lists what breaks at each,
 * leaving out the widths where nothing does.
 */
export async function problemsAtEachWidth(
	page: Page,
	widths: number[]
): Promise<Record<number, string[]>> {
	const found: Record<number, string[]> = {};
	const { height } = page.viewportSize() ?? { height: 800 };
	for (const width of widths) {
		await page.setViewportSize({ width, height });
		await page.evaluate(
			() =>
				new Promise<void>((done) =>
					requestAnimationFrame(() => requestAnimationFrame(() => done()))
				)
		);
		const problems = await layoutProblems(page);
		if (problems.length > 0) found[width] = problems;
	}
	return found;
}
