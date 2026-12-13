import type { Reroute } from '@sveltejs/kit';
import { toInternal } from '$lib/nav/machine';

/**
 * Another machine's workspace, `/m/<machine-id>/w/<workspace>/…`, opens the
 * same routes as this machine's, with the machine in the workspace's key
 * (sync-service FR-030).
 */
export const reroute: Reroute = ({ url }) => toInternal(url.pathname);
