<!--
	The handle on the sidebar's right edge, which resizes it while it sits
	beside the main column. Dragging it, or its arrow keys, change the width
	within the sidebar's bounds; Home and End go to them; a double click or
	Enter goes back to 240 px. The width is remembered on this machine. It's a
	quiet line over the sidebar's rule, shown on hover, while dragging, and
	with keyboard focus.
-->
<script lang="ts">
	import { clampSidebarWidth, SIDEBAR_WIDTH, sidebarWidth } from '$lib/prefs/preferences.svelte';
	import { shownSidebarWidth, sidebarMax } from './sidebar-width.svelte';

	/** How far each arrow key moves the edge: two steps of the 4 px grid. */
	const STEP = 8;

	let max = $derived(sidebarMax());
	let width = $derived(shownSidebarWidth());
	/** Where the drag started: the pointer's x and the width then. */
	let drag: { x: number; width: number } | null = $state(null);

	function fit(next: number): number {
		return clampSidebarWidth(next, max);
	}

	function onpointerdown(event: PointerEvent) {
		if (event.button !== 0) return;
		// Keeps the drag from selecting text on its way.
		event.preventDefault();
		(event.currentTarget as HTMLElement).setPointerCapture?.(event.pointerId);
		drag = { x: event.clientX, width };
	}

	function onpointermove(event: PointerEvent) {
		if (drag) sidebarWidth.preview(fit(drag.width + event.clientX - drag.x));
	}

	function end() {
		if (!drag) return;
		drag = null;
		sidebarWidth.set(sidebarWidth.width);
	}

	function onkeydown(event: KeyboardEvent) {
		const keys: Record<string, number> = {
			ArrowLeft: width - STEP,
			ArrowRight: width + STEP,
			Home: SIDEBAR_WIDTH.min,
			End: max,
			Enter: SIDEBAR_WIDTH.default
		};
		const next = keys[event.key];
		if (next === undefined) return;
		event.preventDefault();
		sidebarWidth.set(fit(next));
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
	aria-controls="sidebar"
	aria-orientation="vertical"
	aria-valuemin={SIDEBAR_WIDTH.min}
	aria-valuemax={max}
	aria-valuenow={width}
	style:left="{width - 4}px"
	{onpointerdown}
	{onpointermove}
	onpointerup={end}
	onpointercancel={end}
	onlostpointercapture={end}
	ondblclick={() => sidebarWidth.set(fit(SIDEBAR_WIDTH.default))}
	{onkeydown}
></div>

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
