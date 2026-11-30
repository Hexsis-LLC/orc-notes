// How the person last interacted: by keyboard or by pointer. WebKit keeps
// `:focus-visible` on a focusable container that a click focuses through
// `focus()`, so a container that takes focus, such as the map's canvas,
// shows its ring only after keyboard input, never after a click or a tap.

class Modality {
	/** Whether the last input was a key, rather than a pointer. */
	keyboard = $state(false);
}

export const modality = new Modality();

const modifiers = new Set(['Shift', 'Control', 'Alt', 'Meta', 'CapsLock', 'Fn']);

function set(keyboard: boolean) {
	modality.keyboard = keyboard;
	document.documentElement.dataset.input = keyboard ? 'keyboard' : 'pointer';
}

/** Starts following the input modality, once per document. */
export function followModality(): void {
	if (typeof document === 'undefined' || document.documentElement.dataset.input) return;
	document.documentElement.dataset.input = 'pointer';
	document.addEventListener(
		'keydown',
		(event) => {
			if (!modifiers.has(event.key)) set(true);
		},
		true
	);
	document.addEventListener('pointerdown', () => set(false), true);
}
