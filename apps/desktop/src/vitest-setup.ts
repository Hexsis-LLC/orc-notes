// Unmounts every component rendered by @testing-library/svelte after each test.
import '@testing-library/svelte/vitest';

// The stand-ins below are for jsdom; a test in Node's environment, such as
// the ESLint boundary test, has no DOM to patch.
if (typeof window !== 'undefined') {
	// jsdom doesn't lay pages out, so it has no scrollIntoView.
	Element.prototype.scrollIntoView ??= function () {};

	// jsdom has no ResizeObserver; bind:clientWidth needs one. Sizes stay 0.
	globalThis.ResizeObserver ??= class {
		observe() {}
		unobserve() {}
		disconnect() {}
	};

	// jsdom has no modal dialogs; these stand in for the browser's.
	HTMLDialogElement.prototype.showModal ??= function (this: HTMLDialogElement) {
		this.open = true;
	};
	HTMLDialogElement.prototype.close ??= function (this: HTMLDialogElement) {
		this.open = false;
	};
}
