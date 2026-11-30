import { refreshAll } from '$lib/api';
import { ApiError } from '$lib/api';
import { toasts } from './toasts.svelte';

/**
 * The manual refresh (FR-027): re-reads everything the current view shows,
 * then says it's up to date in a toast (FR-042), or why it couldn't. A
 * fallback only: live updates keep running throughout (ADR 0008).
 */
class ManualRefresh {
	running = $state(false);

	async run(): Promise<void> {
		if (this.running) return;
		this.running = true;
		try {
			await refreshAll();
			toasts.show('Up to date', { glyph: 'refresh' });
		} catch (reason) {
			toasts.error(`Couldn't refresh: ${ApiError.from(reason).message}`);
		} finally {
			this.running = false;
		}
	}
}

export const manualRefresh = new ManualRefresh();
