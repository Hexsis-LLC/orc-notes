import { refreshAll } from '$lib/api';
import { announce } from './announce.svelte';

/**
 * The manual refresh (FR-027): re-reads everything the current view shows,
 * then says so quietly. A fallback only: live updates keep running
 * throughout (ADR 0008).
 */
class ManualRefresh {
	running = $state(false);

	async run(): Promise<void> {
		if (this.running) return;
		this.running = true;
		try {
			await refreshAll();
			announce('Refreshed');
		} finally {
			this.running = false;
		}
	}
}

export const manualRefresh = new ManualRefresh();
