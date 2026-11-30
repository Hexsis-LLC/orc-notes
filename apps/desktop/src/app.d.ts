// See https://svelte.dev/docs/kit/types#app.d.ts
declare global {
	namespace App {
		/**
		 * History state a page reads: the Settings section the menu or a link
		 * opened it at, and whether `orcnotes://app/update` asked it to install
		 * the update.
		 */
		interface PageState {
			section?: 'about' | 'updates';
			update?: boolean;
		}
	}
}

export {};
