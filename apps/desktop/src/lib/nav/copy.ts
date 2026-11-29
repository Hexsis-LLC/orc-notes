import { writeText } from '@tauri-apps/plugin-clipboard-manager';
import { api, ApiError, type ReferenceTarget } from '$lib/api';
import { toasts } from './toasts.svelte';

/**
 * Copies the reference the core builds for a target (FR-016), then says so
 * in a toast, which is announced too (FR-042). Resolves to the reference, or
 * rejects with an ApiError after a toast with the reason.
 */
export async function copyReference(target: ReferenceTarget): Promise<string> {
	try {
		const { reference } = await api.buildReference(target);
		await writeText(reference);
		toasts.show('Link copied', { glyph: 'link' });
		return reference;
	} catch (reason) {
		const error = ApiError.from(reason);
		toasts.error(`Couldn't copy the link: ${error.message}`);
		throw error;
	}
}
