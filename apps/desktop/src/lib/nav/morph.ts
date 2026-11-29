// The transition between a place and the page it opens (FR-034): opening a
// card, row, or item grows the new page out of it; going back shrinks the
// page into it. It shows where you are, so it's short and calm: 220 ms,
// eased, no bounce. Reduced motion switches pages instantly.
//
// The View Transitions API needs Safari 18's WebKit, which not every Mac on
// the app's macOS 13 floor has, so this clips a frozen copy of the page with
// the Web Animations API instead, which every supported WebKit has.

export const MORPH_FOR = 220;
const EASE = 'cubic-bezier(0.2, 0.8, 0.2, 1)';

export function reducedMotion(): boolean {
	return window.matchMedia?.('(prefers-reduced-motion: reduce)').matches ?? false;
}

/** Whether pages morph: motion isn't reduced and the webview can animate. */
export function morphs(): boolean {
	return !reducedMotion() && typeof Element.prototype.animate === 'function';
}

/** The main column's screen, below the toolbar, which changes between pages. */
export function screenElement(): HTMLElement | null {
	return document.querySelector<HTMLElement>('[data-screen]');
}

/** A still copy of the screen as it was, laid over it while pages change. */
export type Frozen = { copy: HTMLElement; box: DOMRect };

/** Lays a still copy of the screen over it, with its scroll positions, before it changes. */
export function freeze(): Frozen | null {
	const screen = screenElement();
	if (!screen || !morphs()) return null;
	const box = screen.getBoundingClientRect();
	const copy = screen.cloneNode(true) as HTMLElement;
	copy.removeAttribute('data-screen');
	copy.setAttribute('aria-hidden', 'true');
	copy.inert = true;
	Object.assign(copy.style, {
		position: 'fixed',
		left: `${box.left}px`,
		top: `${box.top}px`,
		width: `${box.width}px`,
		height: `${box.height}px`,
		margin: '0',
		zIndex: '20',
		pointerEvents: 'none',
		background: 'var(--bg)'
	});
	document.body.append(copy);
	// A copy starts scrolled to the top; put each scrolled box back where it was.
	const from = [screen, ...screen.querySelectorAll<HTMLElement>('*')];
	const to = [copy, ...copy.querySelectorAll<HTMLElement>('*')];
	from.forEach((element, i) => {
		if (element.scrollTop || element.scrollLeft) {
			to[i].scrollTop = element.scrollTop;
			to[i].scrollLeft = element.scrollLeft;
		}
	});
	return { copy, box };
}

/** The clip that shows only `rect` of `box`, with a card's corners. */
function clipTo(rect: DOMRect, box: DOMRect): string {
	const top = Math.max(0, rect.top - box.top);
	const right = Math.max(0, box.right - rect.right);
	const bottom = Math.max(0, box.bottom - rect.bottom);
	const left = Math.max(0, rect.left - box.left);
	return `inset(${top}px ${right}px ${bottom}px ${left}px round 8px)`;
}

const whole = 'inset(0px 0px 0px 0px round 0px)';

/** Takes the frozen copy away. */
export function thaw(frozen: Frozen | null): void {
	frozen?.copy.remove();
}

/**
 * Grows the new screen out of `from`, the place that opened it, over the
 * frozen copy of the page it was on.
 */
export async function grow(frozen: Frozen | null, from: DOMRect): Promise<void> {
	const screen = screenElement();
	if (!frozen || !screen) return thaw(frozen);
	const style = screen.style;
	style.position = 'relative';
	style.zIndex = '21';
	style.background = 'var(--bg)';
	try {
		const options = { duration: MORPH_FOR, easing: EASE };
		const clip = screen.animate({ clipPath: [clipTo(from, frozen.box), whole] }, options);
		await clip.finished;
	} finally {
		style.position = '';
		style.zIndex = '';
		style.background = '';
		thaw(frozen);
	}
}

/** Shrinks the frozen copy of the page you left into `to`, the place you came back to. */
export async function shrink(frozen: Frozen | null, to: HTMLElement | null): Promise<void> {
	if (!frozen) return;
	try {
		const { copy, box } = frozen;
		if (to) {
			const clip = copy.animate(
				[{ clipPath: whole }, { clipPath: clipTo(to.getBoundingClientRect(), box) }],
				{
					duration: MORPH_FOR,
					easing: EASE,
					fill: 'forwards'
				}
			);
			copy.animate([{ opacity: 1 }, { opacity: 0 }], {
				duration: MORPH_FOR / 2,
				delay: MORPH_FOR / 2,
				easing: 'linear',
				fill: 'forwards'
			});
			await clip.finished;
		} else {
			await copy.animate([{ opacity: 1 }, { opacity: 0 }], {
				duration: MORPH_FOR / 2,
				easing: 'linear',
				fill: 'forwards'
			}).finished;
		}
	} finally {
		thaw(frozen);
	}
}

/** Two frames: long enough for a page's own effects, such as a map's camera, to land. */
export function settled(): Promise<void> {
	return new Promise((resolve) =>
		requestAnimationFrame(() => requestAnimationFrame(() => resolve()))
	);
}
