import { writeText } from '@tauri-apps/plugin-clipboard-manager';
import { api, ApiError, type ReferenceTarget } from '$lib/api';
import { announce } from './announce.svelte';

/**
 * Copies the reference the core builds for a target (FR-016), then
 * announces it. Resolves to the reference, or rejects with an ApiError.
 */
export async function copyReference(target: ReferenceTarget): Promise<string> {
	try {
		const { reference } = await api.buildReference(target);
		await writeText(reference);
		announce('Link copied');
		return reference;
	} catch (reason) {
		const error = ApiError.from(reason);
		announce(`Couldn't copy the link: ${error.message}`);
		throw error;
	}
}
