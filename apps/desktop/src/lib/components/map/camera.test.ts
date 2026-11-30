import { describe, expect, it } from 'vitest';
import {
	MAX_ZOOM,
	MIN_ZOOM,
	fit,
	isCamera,
	nextStep,
	panBy,
	pinchFactor,
	reveal,
	centreIfHidden,
	wheelFactor,
	zoomAbout,
	type Camera
} from './camera';

/** Where a map point is drawn on the canvas. */
const onScreen = (camera: Camera, mx: number, my: number) => [
	camera.x + mx * camera.zoom,
	camera.y + my * camera.zoom
];

const view = { width: 1000, height: 600 };

describe('Given the camera at 100%', () => {
	const camera: Camera = { x: 40, y: 20, zoom: 1 };

	describe('When it zooms in by 2× about the canvas point (300, 200)', () => {
		const zoomed = zoomAbout(camera, 300, 200, 2);

		it('Then the map point under (300, 200) stays at (300, 200)', () => {
			expect(onScreen(zoomed, 260, 180)).toEqual([300, 200]);
		});
	});

	describe('When it zooms in far past the end of the range', () => {
		it('Then it stops at 400%', () => {
			expect(zoomAbout(camera, 0, 0, 100).zoom).toBe(MAX_ZOOM);
		});
	});

	describe('When it zooms out far past the end of the range', () => {
		it('Then it stops at 10%', () => {
			expect(zoomAbout(camera, 0, 0, 0.001).zoom).toBe(MIN_ZOOM);
		});
	});

	describe('When it pans by (30, -10)', () => {
		it('Then the map moves by (30, -10) on screen', () => {
			expect(panBy(camera, 30, -10)).toEqual({ x: 70, y: 10, zoom: 1 });
		});
	});
});

describe('Given a map 3000 by 1200 pixels', () => {
	const content = { x: 0, y: 0, width: 3000, height: 1200 };

	describe('When it is fitted to a 1000 by 600 canvas', () => {
		const camera = fit(content, view);
		const [left, top] = onScreen(camera, 0, 0);
		const [right, bottom] = onScreen(camera, 3000, 1200);

		it('Then every card is in view with a margin', () => {
			expect([left >= 48, top >= 48, right <= 952, bottom <= 552]).toEqual([
				true,
				true,
				true,
				true
			]);
		});
	});
});

describe('Given a map 3000 by 1200 pixels fitted from the top left with no padding', () => {
	const camera = fit({ x: 0, y: 0, width: 3000, height: 1200 }, view, 0, 1, 'start');

	describe('When its corners are drawn', () => {
		it('Then it starts at the top left corner and fits the width', () => {
			expect([onScreen(camera, 0, 0), onScreen(camera, 3000, 1200)[0]]).toEqual([[0, 0], 1000]);
		});
	});
});

describe('Given a map smaller than the canvas', () => {
	describe('When it is fitted', () => {
		it('Then it shows at 100%, not enlarged', () => {
			expect(fit({ x: 0, y: 0, width: 400, height: 200 }, view).zoom).toBe(1);
		});
	});
});

describe('Given one card at (2000, 900), 340 by 56', () => {
	const card = { x: 2000, y: 900, width: 340, height: 56 };

	describe('When the camera fits that card', () => {
		const camera = fit(card, view);

		it("Then the card's centre is the canvas's centre", () => {
			expect(onScreen(camera, 2170, 928)).toEqual([500, 300]);
		});
	});

	describe('When it is revealed from a camera that shows the map from (0, 0)', () => {
		const camera = reveal({ x: 0, y: 0, zoom: 1 }, card, view);
		const [left, top] = onScreen(camera, 2000, 900);

		it('Then it comes into view at the nearest edge, 24 pixels in', () => {
			expect([left + 340, top + 56]).toEqual([976, 576]);
		});
	});

	describe('When it is revealed while it is already in view', () => {
		const camera = { x: -1800, y: -700, zoom: 1 };

		it('Then the camera stays where it is', () => {
			expect(reveal(camera, card, view)).toBe(camera);
		});
	});
});

describe('Given the zoom steps', () => {
	describe('When zooming in from 100%', () => {
		it('Then the next step is 125%', () => {
			expect(nextStep(1, 1)).toBe(1.25);
		});
	});

	describe('When zooming out from 37%, between steps', () => {
		it('Then the next step is 25%', () => {
			expect(nextStep(0.37, -1)).toBe(0.25);
		});
	});

	describe('When zooming in from 400%', () => {
		it('Then it stays at 400%', () => {
			expect(nextStep(4, 1)).toBe(MAX_ZOOM);
		});
	});
});

describe('Given wheel events while zooming', () => {
	describe('When a trackpad sends a small upward delta of 4 pixels', () => {
		it('Then it zooms in a little', () => {
			expect(wheelFactor(-4, 0, 600)).toBeCloseTo(Math.exp(0.04));
		});
	});

	describe("When a mouse wheel's notch sends 3 lines down", () => {
		it('Then it zooms out by at most 1.25×', () => {
			expect(wheelFactor(3, 1, 600)).toBeCloseTo(1 / 1.25);
		});
	});
});

describe('Given a pinch', () => {
	describe('When its scale jumps by 3× in one event', () => {
		it('Then it zooms by at most 1.25×', () => {
			expect(pinchFactor(3)).toBe(1.25);
		});
	});

	describe('When its scale is not a number', () => {
		it('Then the zoom stays as it is', () => {
			expect(pinchFactor(Number.NaN)).toBe(1);
		});
	});
});

describe('Given stored cameras', () => {
	describe('When one has a zoom outside the range', () => {
		it('Then it is not a usable camera', () => {
			expect(isCamera({ x: 0, y: 0, zoom: 9 })).toBe(false);
		});
	});

	describe('When one has a position and a zoom in range', () => {
		it('Then it is a usable camera', () => {
			expect(isCamera({ x: -120, y: 40, zoom: 0.5 })).toBe(true);
		});
	});
});

describe('Given a card at (2000, 900), 340 by 56, off screen at 50%', () => {
	const card = { x: 2000, y: 900, width: 340, height: 56 };
	const camera: Camera = { x: 0, y: 0, zoom: 0.5 };

	describe('When it is brought into view', () => {
		const next = centreIfHidden(camera, card, view);

		it('Then it is centred, and the zoom stays at 50%', () => {
			expect([onScreen(next, 2170, 928), next.zoom]).toEqual([[500, 300], 0.5]);
		});
	});

	describe('When it is brought into view while it is already in view', () => {
		const showing: Camera = { x: -800, y: -300, zoom: 0.5 };

		it('Then the camera stays where it is', () => {
			expect(centreIfHidden(showing, card, view)).toBe(showing);
		});
	});
});
