<!--
	The handle on the sidebar's right edge, which resizes it while it sits
	beside the main column. Dragging it, or its arrow keys, change the width
	within the sidebar's bounds; Home and End go to them; a double click or
	Enter goes back to 240 px. The width is remembered on this machine. It's a
	quiet line over the sidebar's rule, shown on hover, while dragging, and
	with keyboard focus.
-->
<script lang="ts">
	import { onDestroy } from 'svelte';
	import { clampSidebarWidth, SIDEBAR_WIDTH, sidebarWidth } from '$lib/prefs/preferences.svelte';
	import { shownSidebarWidth, sidebarMax } from './sidebar-width.svelte';

	/** How far each arrow key moves the edge: two steps of the 4 px grid. */
	const STEP = 8;

	const keysId = $props.id();

	let max = $derived(sidebarMax());
	let width = $derived(shownSidebarWidth());
	/**
	 * The drag under way: where the pointer and the shown width started, and
	 * the width the person chose before it, which a window too narrow to show
	 * it may have clamped.
	 */
	let drag: { x: number; width: number; chosen: number } | null = $state(null);

	function fit(next: number): number {
		return clampSidebarWidth(next, max);
	}

	function onpointerdown(event: PointerEvent) {
		if (event.button !== 0) return;
		const handle = event.currentTarget as HTMLElement;
		// Keeps the drag from selecting text on its way, which also keeps the
		// press from focusing the handle, so it's focused here: the arrow
		// keys can fine-tune the width straight after a drag.
		event.preventDefault();
		handle.focus({ preventScroll: true });
		handle.setPointerCapture?.(event.pointerId);
		drag = { x: event.clientX, width, chosen: sidebarWidth.width };
	}

	function onpointermove(event: PointerEvent) {
		if (!drag) return;
		const next = fit(drag.width + event.clientX - drag.x);
		// Pushing past a bound the window sets moves nothing, so the chosen
		// width stays until the edge really moves.
		if (next !== width) sidebarWidth.preview(next);
	}

	/**
	 * Ends a drag, remembering the width it left. One that left the edge where
	 * it started keeps the width the person chose, so a window that clamps it
	 * doesn't replace it. The dragged width is the preference's, not the shown
	 * one, which a window narrowed mid-drag has already clamped.
	 */
	function end() {
		if (!drag) return;
		const { width: start, chosen } = drag;
		const dragged = sidebarWidth.width;
		drag = null;
		if (dragged === start || dragged === chosen) sidebarWidth.preview(chosen);
		else sidebarWidth.set(dragged);
	}

	// A drag the window narrows into the drawer still keeps its width.
	onDestroy(end);

	/** Moves the edge to `next`, remembering it only when the edge moves. */
	function moveTo(next: number) {
		const fitted = fit(next);
		if (fitted !== width) sidebarWidth.set(fitted);
	}

	/** Back to 240 px: the default is the person's choice, whatever the window shows. */
	function reset() {
		sidebarWidth.set(SIDEBAR_WIDTH.default);
	}

	function onkeydown(event: KeyboardEvent) {
		const keys: Record<string, () => void> = {
			ArrowLeft: () => moveTo(width - STEP),
			ArrowRight: () => moveTo(width + STEP),
			Home: () => moveTo(SIDEBAR_WIDTH.min),
			End: () => moveTo(max),
			Enter: reset
		};
		const action = keys[event.key];
		if (!action) return;
		event.preventDefault();
		action();
	}

	// While a drag runs, the whole window shows the resize cursor and selects
	// no text, wherever the pointer strays.
	$effect(() => {
		if (!drag) return;
		const root = document.documentElement;
		root.dataset.resizing = '';
		return () => delete root.dataset.resizing;
	});
</script>

<!-- A focusable separator with a value is a widget in ARIA, which Svelte's
     check counts as static: it takes focus, the pointer, and keys. -->
<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
<div
	class={['handle', { dragging: drag }]}
	role="separator"
	tabindex="0"
	aria-label="Sidebar width"
	aria-describedby={keysId}
	aria-controls="sidebar"
	aria-orientation="vertical"
	aria-valuemin={SIDEBAR_WIDTH.min}
	aria-valuemax={max}
	aria-valuenow={width}
	aria-valuetext="{width} pixels"
	style:left="{width - 4}px"
	{onpointerdown}
	{onpointermove}
	onpointerup={end}
	onpointercancel={end}
	onlostpointercapture={end}
	ondblclick={reset}
	{onkeydown}
></div>
<!-- Read as the handle's description only, never in the sidebar's flow. -->
<span id={keysId} hidden>Arrow keys resize; Enter resets to 240 pixels.</span>

<style>
	/* 8 px to grab, centred on the sidebar's 1 px rule, over the whole
	   height of the window. */
	.handle {
		position: absolute;
		top: 0;
		bottom: 0;
		z-index: 5;
		width: 8px;
		cursor: col-resize;
		touch-action: none;
	}
	/* The line it shows: 2 px over the rule, which is the sidebar's last
	   pixel. */
	.handle::after {
		content: '';
		position: absolute;
		top: 0;
		bottom: 0;
		left: 3px;
		width: 2px;
		background: transparent;
		transition: background-color var(--fast) var(--ease-out);
	}
	.handle:hover::after {
		background: var(--line-2);
	}
	.handle.dragging::after {
		background: var(--text-3);
	}
	/* Focus shows as the line in the accent, not as a ring round the strip. */
	.handle:focus-visible {
		outline: none;
	}
	:global(:root[data-input='keyboard']) .handle:focus-visible::after {
		background: var(--accent);
	}
	/* Until the drawer's width watcher has run. The breakpoint is
	   DRAWER_QUERY in drawer.svelte.ts: keep them equal. */
	@media (max-width: 719.98px) {
		.handle {
			display: none;
		}
	}
	/* The handle holds the pointer through a drag, so this only backs up its
	   cursor where an engine shows the one under the pointer instead. */
	:global(:root[data-resizing]),
	:global(:root[data-resizing] *) {
		cursor: col-resize;
		user-select: none;
	}
</style>
