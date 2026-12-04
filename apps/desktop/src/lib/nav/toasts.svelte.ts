// Toasts (FR-042): a small line in the window's bottom right corner that
// says an action happened when nothing else on screen shows it, such as
// "Link copied". At most two show; a newer one pushes out the oldest, but
// never one with an action, which stays until it's used or dismissed. Each
// goes after two seconds, waiting while the pointer rests on them, and an
// error stays until it's dismissed, so its reason can be read. Each is
// announced politely, too, with where to find its actions if it has any.

import type { IconName } from '$lib/components/icons';
import { announce } from './announce.svelte';

export type ToastTone = 'info' | 'error';

export type Toast = {
	id: number;
	text: string;
	tone: ToastTone;
	/** The glyph before the text: a check for info and an alert for an error, by default. */
	glyph: IconName;
	/** Whether it stays until dismissed. */
	sticky: boolean;
	/** Buttons beside the text, such as Copy new link; a toast with any stays until dismissed. */
	actions: ToastAction[];
};

export type ToastAction = { label: string; run: () => void | Promise<void> };

/** How long a toast shows. */
export const TOAST_FOR = 2000;
/** How many show at once. */
export const MOST_TOASTS = 2;

class Toasts {
	items = $state<Toast[]>([]);
	#next = 1;
	#timers = new Map<number, ReturnType<typeof setTimeout>>();
	#paused = false;

	/** Shows `text`, and announces it. Returns the toast's ID. */
	show(
		text: string,
		{
			tone = 'info',
			glyph,
			sticky,
			action,
			actions = action ? [action] : []
		}: {
			tone?: ToastTone;
			glyph?: IconName;
			sticky?: boolean;
			action?: ToastAction;
			actions?: ToastAction[];
		} = {}
	): number {
		const toast: Toast = {
			id: this.#next++,
			text,
			tone,
			glyph: glyph ?? (tone === 'error' ? 'alert' : 'check'),
			sticky: sticky ?? (tone === 'error' || actions.length > 0),
			actions
		};
		// The oldest without an action goes while too many show; one with an
		// action stays until it's used or dismissed, so it can't be pushed out
		// before anyone can use it (review round 2 of #139, L1).
		const kept = [...this.items, toast];
		while (kept.length > MOST_TOASTS) {
			const oldest = kept.findIndex((item) => item.actions.length === 0 && item !== toast);
			if (oldest < 0) break;
			kept.splice(oldest, 1);
		}
		for (const gone of this.items) if (!kept.includes(gone)) this.#clear(gone.id);
		this.items = kept;
		if (!toast.sticky && !this.#paused) this.#arm(toast.id);
		// A screen reader hears where to find the actions, too.
		const labels = actions.map((one) => one.label).join(', ');
		announce(
			actions.length === 0
				? text
				: `${text} ${labels} ${actions.length === 1 ? 'is' : 'are'} in the notifications`
		);
		return toast.id;
	}

	/** Shows a failure and its reason, staying until it's dismissed. */
	error(text: string): number {
		return this.show(text, { tone: 'error' });
	}

	dismiss(id: number): void {
		this.#clear(id);
		this.items = this.items.filter((toast) => toast.id !== id);
		// With no toast left the toaster is gone, so the pointer can't rest on
		// it and no pointerleave will come: the next toast times out again.
		if (this.items.length === 0) this.#paused = false;
	}

	/** Holds every toast while the pointer rests on them. */
	pause(): void {
		this.#paused = true;
		for (const id of [...this.#timers.keys()]) this.#clear(id);
	}

	/** Lets them go again, each with its full time. */
	resume(): void {
		this.#paused = false;
		for (const toast of this.items) if (!toast.sticky) this.#arm(toast.id);
	}

	/** Takes every toast away, for tests. */
	clear(): void {
		for (const id of [...this.#timers.keys()]) this.#clear(id);
		this.items = [];
		this.#paused = false;
	}

	#arm(id: number): void {
		this.#clear(id);
		this.#timers.set(
			id,
			setTimeout(() => this.dismiss(id), TOAST_FOR)
		);
	}

	#clear(id: number): void {
		clearTimeout(this.#timers.get(id));
		this.#timers.delete(id);
	}
}

/** The app's toasts. */
export const toasts = new Toasts();
