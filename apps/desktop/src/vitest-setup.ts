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
	// A browser fires `close` when an open dialog closes, which a component may
	// listen for to return focus.
	HTMLDialogElement.prototype.close ??= function (this: HTMLDialogElement) {
		if (!this.open) return;
		this.open = false;
		this.dispatchEvent(new Event('close'));
	};
}
