// Unmounts every component rendered by @testing-library/svelte after each test.
import '@testing-library/svelte/vitest';

// jsdom doesn't lay pages out, so it has no scrollIntoView.
Element.prototype.scrollIntoView ??= function () {};

// jsdom has no ResizeObserver; bind:clientWidth needs one. Sizes stay 0.
globalThis.ResizeObserver ??= class {
	observe() {}
	unobserve() {}
	disconnect() {}
};
