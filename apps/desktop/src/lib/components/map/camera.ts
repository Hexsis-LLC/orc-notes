// The map's camera (FR-032): where the map is drawn on the canvas, as pure
// arithmetic. A map point (mx, my) is drawn at (x + mx × zoom, y + my × zoom)
// on the canvas.

export type Camera = { x: number; y: number; zoom: number };
export type Size = { width: number; height: number };
export type Rect = { x: number; y: number; width: number; height: number };

/** The zoom's range, 10% to 400%. */
export const MIN_ZOOM = 0.1;
export const MAX_ZOOM = 4;

/** What zoom in and zoom out step through. */
export const ZOOM_STEPS = [0.1, 0.25, 0.5, 0.75, 1, 1.25, 1.5, 2, 3, 4] as const;

/** How far an arrow key pans, in screen pixels, and with Shift. */
export const ARROW_STEP = { near: 64, far: 256 } as const;

/** The room a fitted map keeps from the canvas's edges, in screen pixels. */
export const FIT_PADDING = 48;

/** The most one wheel event or one pinch event changes the zoom by. */
const MOST_PER_EVENT = 1.25;
/** How much one pixel of wheel delta zooms, as an exponent. */
const PER_PIXEL = 0.01;
/** A wheel line, in pixels. */
const LINE_PIXELS = 16;

export const DEFAULT_CAMERA: Camera = { x: 0, y: 0, zoom: 1 };

export function clampZoom(zoom: number): number {
	if (!Number.isFinite(zoom)) return 1;
	return Math.min(MAX_ZOOM, Math.max(MIN_ZOOM, zoom));
}

/** The camera moved by a screen delta. */
export function panBy(camera: Camera, dx: number, dy: number): Camera {
	return { ...camera, x: camera.x + dx, y: camera.y + dy };
}

/**
 * The camera zoomed by `factor` about a canvas point, which keeps showing the
 * same map point, within the zoom's range.
 */
export function zoomAbout(camera: Camera, px: number, py: number, factor: number): Camera {
	const zoom = clampZoom(camera.zoom * factor);
	const scale = zoom / camera.zoom;
	return { zoom, x: px - (px - camera.x) * scale, y: py - (py - camera.y) * scale };
}

/** The camera at `zoom` about a canvas point. */
export function zoomTo(camera: Camera, px: number, py: number, zoom: number): Camera {
	// Exactly `zoom`, not `zoom` reached through a factor, so a step is the step.
	const target = clampZoom(zoom);
	const scale = target / camera.zoom;
	return { zoom: target, x: px - (px - camera.x) * scale, y: py - (py - camera.y) * scale };
}

/** A wheel delta in pixels, from lines or pages. */
export function wheelPixels(delta: number, deltaMode: number, pageHeight: number): number {
	return delta * (deltaMode === 1 ? LINE_PIXELS : deltaMode === 2 ? pageHeight : 1);
}

/**
 * The factor one zooming wheel event changes the zoom by: in for an upward
 * delta, out for a downward one, in proportion to the delta and at most
 * ×1.25, so a trackpad's small deltas track the fingers and a mouse wheel's
 * notch is a step.
 */
export function wheelFactor(deltaY: number, deltaMode: number, pageHeight: number): number {
	const pixels = wheelPixels(deltaY, deltaMode, pageHeight);
	const exponent = Math.min(Math.abs(pixels) * PER_PIXEL, Math.log(MOST_PER_EVENT));
	return Math.exp(pixels > 0 ? -exponent : exponent);
}

/** The factor a pinch's change in scale zooms by, at most ×1.25 either way. */
export function pinchFactor(change: number): number {
	if (!Number.isFinite(change) || change <= 0) return 1;
	return Math.min(MOST_PER_EVENT, Math.max(1 / MOST_PER_EVENT, change));
}

/** The next zoom step up or down from `zoom`, or the end of the range. */
export function nextStep(zoom: number, direction: 1 | -1): number {
	const steps = [...ZOOM_STEPS];
	const found =
		direction > 0
			? steps.find((step) => step > zoom * 1.001)
			: steps.reverse().find((step) => step < zoom * 0.999);
	return found ?? (direction > 0 ? MAX_ZOOM : MIN_ZOOM);
}

/**
 * The camera that shows `content` whole with `padding` round it, never above
 * `most` zoom: in the middle of the canvas, or from its top left corner.
 */
export function fit(
	content: Rect,
	view: Size,
	padding = FIT_PADDING,
	most = 1,
	anchor: 'centre' | 'start' = 'centre'
): Camera {
	const wide = Math.max(1, view.width - padding * 2);
	const tall = Math.max(1, view.height - padding * 2);
	const zoom = clampZoom(
		Math.min(most, wide / Math.max(1, content.width), tall / Math.max(1, content.height))
	);
	if (anchor === 'start')
		return { zoom, x: padding - content.x * zoom, y: padding - content.y * zoom };
	return {
		zoom,
		x: (view.width - content.width * zoom) / 2 - content.x * zoom,
		y: (view.height - content.height * zoom) / 2 - content.y * zoom
	};
}

/**
 * The camera that brings `rect` into view with `padding` round it, moving as
 * little as it can, at the zoom it has; the same camera when it's in view.
 */
export function reveal(camera: Camera, rect: Rect, view: Size, padding = 24): Camera {
	const left = camera.x + rect.x * camera.zoom;
	const top = camera.y + rect.y * camera.zoom;
	const right = left + rect.width * camera.zoom;
	const bottom = top + rect.height * camera.zoom;
	let dx = 0;
	let dy = 0;
	if (left < padding) dx = padding - left;
	else if (right > view.width - padding)
		dx = Math.max(padding - left, view.width - padding - right);
	if (top < padding) dy = padding - top;
	else if (bottom > view.height - padding)
		dy = Math.max(padding - top, view.height - padding - bottom);
	return dx === 0 && dy === 0 ? camera : panBy(camera, dx, dy);
}

/**
 * The camera with `rect` in view: the same camera when it's in view with
 * `padding` round it, or else, at the zoom it has, centred on it.
 */
export function centreIfHidden(camera: Camera, rect: Rect, view: Size, padding = 24): Camera {
	if (reveal(camera, rect, view, padding) === camera) return camera;
	return {
		zoom: camera.zoom,
		x: view.width / 2 - (rect.x + rect.width / 2) * camera.zoom,
		y: view.height / 2 - (rect.y + rect.height / 2) * camera.zoom
	};
}

/** Whether a stored value is a usable camera. */
export function isCamera(value: unknown): value is Camera {
	if (!value || typeof value !== 'object') return false;
	const { x, y, zoom } = value as Record<string, unknown>;
	return (
		Number.isFinite(x) &&
		Number.isFinite(y) &&
		Number.isFinite(zoom) &&
		(zoom as number) >= MIN_ZOOM &&
		(zoom as number) <= MAX_ZOOM
	);
}
