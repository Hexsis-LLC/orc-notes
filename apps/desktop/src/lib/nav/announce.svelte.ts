/**
 * Polite announcements for assistive technology (NFR-006): copy
 * confirmations, a finished refresh, and changes to counts. The Announcer
 * component in the root layout reads this.
 */
class Announcements {
	message = $state('');
	#clear: ReturnType<typeof setTimeout> | undefined;

	say(message: string): void {
		// Clearing first makes a repeated message announce again.
		this.message = '';
		clearTimeout(this.#clear);
		queueMicrotask(() => {
			this.message = message;
			this.#clear = setTimeout(() => (this.message = ''), 4000);
		});
	}
}

export const announcements = new Announcements();

export function announce(message: string): void {
	announcements.say(message);
}

/**
 * Announces a count when it changes while the calling component is mounted,
 * but not when it's first read (FR-015).
 */
export function announceCountChanges(
	count: () => number | undefined,
	describe: (count: number) => string
): void {
	let last: number | undefined;
	$effect(() => {
		const next = count();
		if (next === undefined) return;
		if (last !== undefined && next !== last) announce(describe(next));
		last = next;
	});
}

/**
 * Announces `message` while the calling component is mounted: when it first
 * shows and whenever the message changes, but not when what it was made
 * from is read again unchanged.
 */
export function announceWhileShown(message: () => string): void {
	const current = $derived(message());
	// Speaking is a side effect, not state anything derives from. It can't
	// loop: the effect reads only `current`, never `announcements.message`,
	// which `say` writes.
	$effect(() => {
		announce(current);
	});
}
