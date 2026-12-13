import { redirect } from '@sveltejs/kit';
import { resolve } from '$lib/nav/route';
import { lastView } from '$lib/prefs/preferences.svelte';

// A workspace opens in the view last used in it, or the list (FR-008).
export function load({ params }) {
	const workspace = params.workspace;
	switch (lastView(workspace)) {
		case 'map':
			redirect(307, resolve('/w/[workspace]/map', { workspace }));
			break;
		case 'kanban':
			redirect(307, resolve('/w/[workspace]/kanban', { workspace }));
			break;
		default:
			redirect(307, resolve('/w/[workspace]/list', { workspace }));
	}
}
