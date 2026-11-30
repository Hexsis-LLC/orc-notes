import { goto } from '$app/navigation';
import { toasts } from './toasts.svelte';
import { api, ApiError } from '$lib/api';

/**
 * The one router every reference goes through: the Open reference field,
 * a deep link, and an orcnotes:// link in Markdown (ADR 0009). The core
 * parses and resolves the reference, then the app goes to its route. On
 * failure the current view stays as it was and the error comes back.
 */
export async function openReference(
	text: string
): Promise<{ ok: true } | { ok: false; error: ApiError }> {
	const reference = text.trim();
	if (!reference) {
		return {
			ok: false,
			error: new ApiError('INVALID_REFERENCE', 'Paste a reference that starts with orcnotes://.')
		};
	}
	try {
		const { route } = await api.resolveReference(reference);
		// The route is an app path the backend built from a parsed reference.
		// eslint-disable-next-line svelte/no-navigation-without-resolve
		await goto(route);
		return { ok: true };
	} catch (reason) {
		const error = ApiError.from(reason);
		// The field shows it inline too; a link from macOS or a note has only this.
		toasts.error(`Couldn't open ${reference}: ${error.message}`);
		return { ok: false, error };
	}
}
