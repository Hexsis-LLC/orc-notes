/**
 * A reactive stand-in for `$app/state`'s `page`, for tests that move a
 * reused page to another route: mock `$app/state` with it, then set
 * `testPage.params` or `testPage.url` as SvelteKit would.
 */
export const testPage = $state({
	params: {} as Record<string, string>,
	// Tests replace the URL whole, as SvelteKit does, and never change it in place.
	// eslint-disable-next-line svelte/prefer-svelte-reactivity
	url: new URL('http://app/'),
	state: {} as Record<string, unknown>
});
