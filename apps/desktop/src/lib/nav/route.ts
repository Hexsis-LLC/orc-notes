import { resolve as kitResolve } from '$app/paths';
import { toVisible } from './machine';

/**
 * SvelteKit's `resolve`, giving another machine's workspace routes the path
 * people see, `/m/<machine-id>/w/<workspace>/…` (sync-service FR-030).
 */
export const resolve = ((...args: Parameters<typeof kitResolve>) =>
	toVisible(kitResolve(...args))) as typeof kitResolve;
