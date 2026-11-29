// See https://svelte.dev/docs/kit/types#app.d.ts
declare global {
	namespace App {
		/** History state a page reads: the Settings section the menu opened it at. */
		interface PageState {
			section?: 'about';
		}
	}
}

export {};
