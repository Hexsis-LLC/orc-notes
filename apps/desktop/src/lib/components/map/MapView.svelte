<!--
	The map's canvas (FR-006, FR-026, FR-032): cards placed by the layout model,
	Bézier arrows along "blocked by" links, and fog cards, on a canvas that pans
	and zooms like Figma's. Pointing at or focusing a card lights its whole
	chain; cards take focus in column order, and a focused card comes into
	view. Cards that don't match the filters are dimmed and keep their places
	(FR-009). In a narrow window the same cards show as a list.
-->
<script lang="ts">
	import type { Marks } from '$lib/api';
	import { onDestroy, onMount, untrack } from 'svelte';
	import type { Attachment } from 'svelte/attachments';
	import { resolve } from '$lib/nav/route';
	import { arrival } from '$lib/nav/arrival';
	import { followModality, modality } from '$lib/nav/modality.svelte';
	import { rememberCamera, rememberedCamera } from '$lib/prefs/preferences.svelte';
	import Icon from '../Icon.svelte';
	import { itemKey, onMachine } from '$lib/nav/machine';
	import MachineMark from '../MachineMark.svelte';
	import SessionLink from '../SessionLink.svelte';
	import StatusGlyph from '../StatusGlyph.svelte';
	import {
		ARROW_STEP,
		centreIfHidden,
		DEFAULT_CAMERA,
		fit,
		nextStep,
		panBy,
		pinchFactor,
		wheelFactor,
		wheelPixels,
		zoomAbout,
		zoomTo,
		type Camera,
		type Rect
	} from './camera';
	import MapCardView from './MapCard.svelte';
	import {
		chainOf,
		geometry,
		stateLabels,
		type FogCard,
		type MapCard,
		type MapLayout
	} from './layout';
	import KeyToggle from './KeyToggle.svelte';
	import ZoomControl from './ZoomControl.svelte';

	let {
		layout,
		workspace,
		label,
		matches = null,
		view = null,
		focus = null
	}: {
		layout: MapLayout;
		workspace: string;
		label: string;
		/** The keys of the entries that match the filters, or null when nothing is filtered. */
		matches?: Set<string> | null;
		/** The key this map's pan and zoom are remembered by, or null to forget them. */
		view?: string | null;
		/** The entry whose card the map opens centred on, from `?focus=`. */
		focus?: string | null;
	} = $props();

	/** The padding around the cards: the 24 px gutter, and 16 px above. */
	const pad = { x: 24, y: 16 };
	/** Narrower than this, the map shows as a list. */
	const narrowBelow = 640;

	/** How long a discrete zoom eases for, and how long after a gesture its compositing layer lasts. */
	const easeFor = 160;
	const settleAfter = 160;
	/** How long the pan and zoom rest before they're remembered. */
	const rememberAfter = 250;

	let active = $state<string | null>(null);
	let width = $state(0);
	let height = $state(0);
	let chain = $derived(active && layout.cards[active] ? chainOf(layout, active) : null);
	let narrow = $derived(width > 0 && width < narrowBelow);

	let canvas: HTMLDivElement | undefined;
	let sized = $derived(width > 0 && height > 0);
	/**
	 * Where the map is drawn, or null until the canvas has a size. It opens
	 * centred on the entry in `?focus=`, or where it was left on this
	 * machine, or fitted; and centres again when `?focus=` changes. Moving
	 * the map assigns it.
	 */
	let camera = $derived.by((): Camera | null => {
		if (!sized) return null;
		const entry = focus;
		return untrack(() => {
			const remembered = view ? rememberedCamera(view) : null;
			// Back and Forward return to the map as it was left (FR-038).
			if (arrival.byHistory && remembered) return remembered;
			return (entry ? centredOn(entry) : null) ?? remembered ?? fitted();
		});
	});
	let shown = $derived(camera ?? DEFAULT_CAMERA);
	/** Easing a discrete zoom, such as a button's. */
	let easing = $state(false);
	/** In the middle of a gesture, so the map keeps its compositing layer. */
	let moving = $state(false);
	/** The canvas itself has focus. */
	let focused = $state(false);
	/**
	 * The canvas's focus ring shows only for keyboard focus: WebKit keeps
	 * :focus-visible after a click, so the last input decides (FR-039).
	 */
	let ringed = $derived(focused && modality.keyboard);
	onMount(followModality);

	/** The dot grid's spacing on the map, on the spacing scale. */
	const DOT = 24;
	/** Below 50%, every 4th dot shows, so the grid never turns into noise. */
	let dotEvery = $derived(shown.zoom < 0.5 ? 4 : 1);
	let dotSize = $derived(DOT * dotEvery * shown.zoom);
	/** Below 20%, the dots fade out, gone at 10%. */
	let dotOpacity = $derived(Math.min(1, Math.max(0, (shown.zoom - 0.1) / 0.1)));
	/** Space is held, so a drag anywhere pans. */
	let spaceHeld = $state(false);
	/** The drag that's panning the map. */
	let drag = $state<{ pointer: number; x: number; y: number } | null>(null);
	/** A WebKit pinch's scale at its last change. */
	let pinchScale: number | null = null;

	let size = $derived({ width, height });
	let content = $derived<Rect>({
		x: 0,
		y: 0,
		width: layout.width + pad.x * 2,
		height: layout.height + pad.y * 2
	});

	const timers = { ease: 0, settle: 0, remember: 0 };
	/** The camera waiting to be remembered, kept even when the map closes first. */
	let unsaved: Camera | null = null;
	onDestroy(() => {
		clearTimeout(timers.ease);
		clearTimeout(timers.settle);
		clearTimeout(timers.remember);
		if (view && unsaved) rememberCamera(view, unsaved);
	});

	function reducedMotion(): boolean {
		return window.matchMedia?.('(prefers-reduced-motion: reduce)').matches ?? false;
	}

	/** The rectangle a card or a fog card covers on the map. */
	function cardRect(id: string): Rect | null {
		const card = layout.cards[id];
		return card
			? { x: card.x + pad.x, y: card.y + pad.y, width: card.width, height: card.height }
			: null;
	}

	/**
	 * The whole map in view from the canvas's top left, its own padding the
	 * margin, so at 100% the cards sit on the gutter.
	 */
	function fitted(): Camera {
		return fit(content, size, 0, 1, 'start');
	}

	/** The camera that centres a card at a zoom that shows it whole, never above 100%. */
	function centredOn(id: string): Camera | null {
		const rect = cardRect(id);
		return rect ? fit(rect, size) : null;
	}

	/**
	 * Moves the camera. A discrete move, such as a button's, eases unless
	 * motion is reduced; a gesture's follows the fingers.
	 */
	function move(next: Camera, how: 'ease' | 'gesture' | 'jump' = 'jump') {
		if (!camera) return;
		camera = next;
		clearTimeout(timers.ease);
		easing = how === 'ease' && !reducedMotion();
		if (easing) timers.ease = window.setTimeout(() => (easing = false), easeFor);
		if (how === 'gesture') {
			moving = true;
			clearTimeout(timers.settle);
			timers.settle = window.setTimeout(() => (moving = false), settleAfter);
		}
		clearTimeout(timers.remember);
		const key = view;
		if (!key) return;
		unsaved = next;
		timers.remember = window.setTimeout(() => {
			rememberCamera(key, next);
			unsaved = null;
		}, rememberAfter);
	}

	// Wheel events and WebKit's pinch gestures are taken with non-passive
	// listeners, so the page never scrolls or zooms instead of the map.
	const gestures: Attachment<HTMLDivElement> = (element) => {
		canvas = element;
		const options = { passive: false } as const;
		element.addEventListener('wheel', onwheel, options);
		element.addEventListener('gesturestart', ongesturestart, options);
		element.addEventListener('gesturechange', ongesturechange, options);
		element.addEventListener('gestureend', ongestureend, options);
		return () => {
			element.removeEventListener('wheel', onwheel);
			element.removeEventListener('gesturestart', ongesturestart);
			element.removeEventListener('gesturechange', ongesturechange);
			element.removeEventListener('gestureend', ongestureend);
			if (canvas === element) canvas = undefined;
		};
	};

	/** A client point on the canvas. */
	function local(event: { clientX: number; clientY: number }): [number, number] {
		const box = canvas?.getBoundingClientRect();
		return [event.clientX - (box?.left ?? 0), event.clientY - (box?.top ?? 0)];
	}

	function onwheel(event: WheelEvent) {
		event.preventDefault();
		if (!camera) return;
		if (event.ctrlKey || event.metaKey) {
			// WebKit also sends a pinch as gesture events; those zoom it.
			if (pinchScale !== null) return;
			const [x, y] = local(event);
			move(zoomAbout(camera, x, y, wheelFactor(event.deltaY, event.deltaMode, height)), 'gesture');
		} else {
			const dx = wheelPixels(event.deltaX, event.deltaMode, width);
			const dy = wheelPixels(event.deltaY, event.deltaMode, height);
			move(panBy(camera, -dx, -dy), 'gesture');
		}
	}

	type Gesture = Event & { scale?: number; clientX?: number; clientY?: number };

	function ongesturestart(event: Gesture) {
		event.preventDefault();
		pinchScale = event.scale ?? 1;
	}

	function ongesturechange(event: Gesture) {
		event.preventDefault();
		if (!camera || pinchScale === null) return;
		const scale = event.scale ?? 1;
		const factor = pinchFactor(scale / pinchScale);
		pinchScale = scale;
		const [x, y] =
			event.clientX === undefined ? [width / 2, height / 2] : local(event as MouseEvent);
		move(zoomAbout(camera, x, y, factor), 'gesture');
	}

	function ongestureend(event: Gesture) {
		event.preventDefault();
		pinchScale = null;
	}

	/** Whether a drag that starts here belongs to what's under it, not the canvas. */
	function ownsDrag(target: EventTarget | null): boolean {
		return target instanceof Element && target.closest('[data-entry], a, button') !== null;
	}

	function onpointerdown(event: PointerEvent) {
		if (!camera) return;
		const middle = event.button === 1;
		if (event.button !== 0 && !middle) return;
		if (!middle && !spaceHeld && ownsDrag(event.target)) return;
		// Taking the pointer stops the browser focusing what was pressed, so the
		// canvas takes focus itself and arrow keys pan it.
		event.preventDefault();
		if (!ownsDrag(event.target)) canvas?.focus({ preventScroll: true });
		drag = { pointer: event.pointerId, x: event.clientX, y: event.clientY };
		canvas?.setPointerCapture?.(event.pointerId);
	}

	function onpointermove(event: PointerEvent) {
		if (!camera || !drag || drag.pointer !== event.pointerId) return;
		const dx = event.clientX - drag.x;
		const dy = event.clientY - drag.y;
		drag = { ...drag, x: event.clientX, y: event.clientY };
		move(panBy(camera, dx, dy), 'gesture');
	}

	function onpointerup(event: PointerEvent) {
		if (drag?.pointer !== event.pointerId) return;
		drag = null;
		if (canvas?.hasPointerCapture?.(event.pointerId)) canvas.releasePointerCapture(event.pointerId);
	}

	const arrows: Record<string, [number, number]> = {
		ArrowLeft: [1, 0],
		ArrowRight: [-1, 0],
		ArrowUp: [0, 1],
		ArrowDown: [0, -1]
	};

	// Arrow keys pan while the canvas itself has focus, not a card.
	function oncanvaskeydown(event: KeyboardEvent) {
		const direction = arrows[event.key];
		if (!camera || !direction || event.target !== canvas) return;
		if (event.metaKey || event.ctrlKey || event.altKey) return;
		event.preventDefault();
		const step = event.shiftKey ? ARROW_STEP.far : ARROW_STEP.near;
		move(panBy(camera, direction[0] * step, direction[1] * step));
	}

	function typing(target: EventTarget | null): boolean {
		return (
			target instanceof HTMLElement &&
			(target.isContentEditable || target.closest('input, textarea, select') !== null)
		);
	}

	function zoomStep(direction: 1 | -1) {
		if (camera)
			move(zoomTo(camera, width / 2, height / 2, nextStep(camera.zoom, direction)), 'ease');
	}
	function zoomReset() {
		if (camera) move(zoomTo(camera, width / 2, height / 2, 1), 'ease');
	}
	function zoomFit() {
		if (camera) move(fitted(), 'ease');
	}

	// Cmd +, Cmd −, and Cmd 0 zoom in, out, and to 100%; Shift 1 fits. Space
	// held turns a drag anywhere into a pan.
	function onwindowkeydown(event: KeyboardEvent) {
		if (!camera || narrow || event.defaultPrevented || typing(event.target)) return;
		const command = (event.metaKey || event.ctrlKey) && !event.altKey;
		if (command && (event.key === '=' || event.key === '+')) {
			event.preventDefault();
			zoomStep(1);
		} else if (command && (event.key === '-' || event.key === '_')) {
			event.preventDefault();
			zoomStep(-1);
		} else if (command && !event.shiftKey && event.key === '0') {
			event.preventDefault();
			zoomReset();
		} else if (
			event.shiftKey &&
			!event.metaKey &&
			!event.ctrlKey &&
			!event.altKey &&
			(event.code === 'Digit1' || event.key === '!')
		) {
			event.preventDefault();
			zoomFit();
		} else if (event.key === ' ' && !(event.target instanceof HTMLButtonElement)) {
			if (!event.repeat) spaceHeld = true;
			// Space would scroll the page or follow nothing; on the map it's the hand.
			if (canvas?.contains(event.target as Node) || event.target === document.body)
				event.preventDefault();
		}
	}

	function onwindowkeyup(event: KeyboardEvent) {
		if (event.key === ' ') spaceHeld = false;
	}

	// A card that takes focus and isn't in view, such as the card you come
	// back to, is centred.
	function onfocusin(event: FocusEvent) {
		const id = (event.target as Element | null)
			?.closest('[data-entry]')
			?.getAttribute('data-entry');
		const rect = id ? cardRect(id) : null;
		if (camera && rect) {
			const next = centreIfHidden(camera, rect, size);
			if (next !== camera) move(next);
		}
	}

	// Focus can scroll even a canvas that hides its overflow; the camera
	// moves the map instead.
	function onscroll() {
		if (canvas && (canvas.scrollLeft || canvas.scrollTop)) {
			canvas.scrollLeft = 0;
			canvas.scrollTop = 0;
		}
	}

	function activate(id: string) {
		active = id;
	}
	function deactivate(id: string) {
		if (active === id) active = null;
	}

	function arrow(from: string, to: string): string {
		const a = layout.cards[from];
		const b = layout.cards[to];
		const x1 = a.x + a.width + pad.x;
		const y1 = a.y + a.height / 2 + pad.y;
		const x2 = b.x + pad.x - 2;
		const y2 = b.y + b.height / 2 + pad.y;
		const mid = (x1 + x2) / 2;
		return `M${x1} ${y1} C${mid} ${y1} ${mid} ${y2} ${x2} ${y2}`;
	}

	function tether(fog: FogCard): string {
		const card = layout.cards[fog.beside!];
		const y = card.y + Math.min(card.height, geometry.cardHeight) / 2 + pad.y;
		const x1 = card.x + card.width + pad.x;
		const x2 = fog.x + pad.x;
		const y2 = fog.y + fog.height / 2 + pad.y;
		return y === y2 ? `M${x1} ${y} H${x2}` : `M${x1} ${y} H${x1 + 16} V${y2} H${x2}`;
	}

	/**
	 * The entry a fog card names: the card it sits beside, or the entry it
	 * still names at the end of its lane, such as a deleted one or one that
	 * moved to another session.
	 */
	function named(fog: FogCard): string | null {
		return fog.beside ? layout.cards[fog.beside].id : fog.item.entry;
	}

	/** What a card waits for, by the IDs its own machine gives them. */
	function blockers(card: MapCard): string {
		return [...card.blockedBy.map((key) => layout.cards[key].id), ...card.outside].join(', ');
	}

	/** Whose a narrow row is, in the words of MachineMark. */
	function whose(marks: Marks): string {
		return marks.read_only && marks.machine ? ` · on ${marks.machine.name}, read-only` : '';
	}

	let tethered = $derived(layout.lanes.flatMap((lane) => lane.fog.filter((f) => f.beside)));
</script>

<svelte:window
	onkeydown={onwindowkeydown}
	onkeyup={onwindowkeyup}
	onblur={() => (spaceHeld = false)}
/>

<div class={['frame', { narrow }]} bind:clientWidth={width} bind:clientHeight={height}>
	{#if narrow}
		<div class="list" role="region" aria-label={label}>
			{#each layout.lanes as lane (lane.key)}
				<section
					aria-label={lane.session ? `Session ${lane.session}${onMachine(lane.whose)}` : undefined}
				>
					{#if lane.session}<h2 class="lane-head">
							<SessionLink workspace={itemKey(workspace, lane.whose)} session={lane.session} />
							<MachineMark item={lane.whose} />
						</h2>{/if}
					<ol>
						{#each lane.cards as card (card.key)}
							<li class={[card.state, { dimmed: matches && !matches.has(card.key) }]}>
								<span class="id">{card.id}</span>
								<StatusGlyph state={card.state} />
								<a
									href={card.drills
										? resolve('/w/[workspace]/map/entry/[entry]', {
												workspace: itemKey(workspace, card.whose),
												entry: card.id
											})
										: resolve('/w/[workspace]/entry/[entry]', {
												workspace: itemKey(workspace, card.whose),
												entry: card.id
											})}
								>
									{card.title}
								</a>
								<span class="meta">
									{stateLabels[card.state]}{card.blockedBy.length || card.outside.length
										? ` · after ${blockers(card)}`
										: ''}{card.children
										? ` · ${card.children} ${card.children === 1 ? 'child' : 'children'}`
										: ''}{card.fog ? ` · ${card.fog} fog` : ''}{whose(card.whose)}
								</span>
							</li>
						{/each}
						{#each lane.fog as fog (fog.key)}
							<li class={['fog', { dismissed: fog.dismissed }]}>
								<span class="id">{fog.item.id}</span>
								<Icon name="fog" />
								<span class="text">{fog.item.title}</span>
								<span class="meta">
									{fog.dismissed
										? `Dismissed: ${fog.item.reason ?? 'no reason given'}`
										: 'Fog'}{named(fog) ? ` · on ${named(fog)}` : ''}{whose(fog.whose)}
								</span>
							</li>
						{/each}
					</ol>
				</section>
			{/each}
		</div>
	{:else}
		<!-- The canvas region takes focus and keys so arrow keys can pan it; its cards stay links. -->
		<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
		<div
			class={['canvas', { grab: spaceHeld, grabbing: drag !== null, ring: ringed, easing }]}
			style:--dot-size="{dotSize}px"
			style:--dot-x="{shown.x}px"
			style:--dot-y="{shown.y}px"
			style:--dot-opacity={dotOpacity}
			{@attach gestures}
			role="region"
			aria-label={label}
			aria-roledescription="canvas"
			tabindex="0"
			onkeydown={oncanvaskeydown}
			{onpointerdown}
			{onpointermove}
			{onpointerup}
			onpointercancel={onpointerup}
			{onfocusin}
			onfocus={() => (focused = true)}
			onblur={() => (focused = false)}
			{onscroll}
		>
			<div
				class={['map', { easing, moving }]}
				style:width="{content.width}px"
				style:height="{content.height}px"
				style:transform="translate({shown.x}px, {shown.y}px) scale({shown.zoom})"
			>
				<svg
					class="arrows"
					width={layout.width + pad.x * 2}
					height={layout.height + pad.y * 2}
					aria-hidden="true"
				>
					<defs>
						<marker
							id="map-head"
							viewBox="0 0 8 8"
							refX="7"
							refY="4"
							markerWidth="8"
							markerHeight="8"
							orient="auto"
						>
							<path d="M0 0.5 7.5 4 0 7.5z" fill="context-stroke" />
						</marker>
					</defs>
					{#each layout.edges as edge (`${edge.from}-${edge.to}`)}
						<path
							class={[
								'edge',
								{
									done: layout.cards[edge.from].state === 'done',
									lit: chain?.has(edge.from) && chain?.has(edge.to),
									faded: chain && !(chain.has(edge.from) && chain.has(edge.to))
								}
							]}
							d={arrow(edge.from, edge.to)}
							marker-end="url(#map-head)"
						/>
					{/each}
					{#each tethered as fog (fog.key)}
						<path class="tether" d={tether(fog)} />
					{/each}
				</svg>

				{#each layout.lanes as lane (lane.key)}
					{#if lane.session}
						<h2 class="lane-label" style:top="{lane.y + pad.y}px">
							<SessionLink workspace={itemKey(workspace, lane.whose)} session={lane.session} />
							<MachineMark item={lane.whose} />
						</h2>
					{/if}
					{#each lane.cards as card (card.key)}
						<MapCardView
							card={{ ...card, x: card.x + pad.x, y: card.y + pad.y }}
							{workspace}
							lit={chain?.has(card.key) ?? false}
							faded={chain !== null && !chain.has(card.key)}
							dimmed={matches !== null && !matches.has(card.key)}
							onactivate={activate}
							ondeactivate={deactivate}
						/>
					{/each}
					{#each lane.fog as fog (fog.key)}
						<div
							class={['fog-card', { dismissed: fog.dismissed }]}
							style:left="{fog.x + pad.x}px"
							style:top="{fog.y + pad.y}px"
							style:width="{fog.width}px"
							style:height="{fog.height}px"
						>
							<span class="top">
								<Icon name="fog" />
								<span>{fog.dismissed ? 'Dismissed fog' : 'Fog'}</span>
								<MachineMark item={fog.whose} />
								<span class="on">{named(fog) ? `on ${named(fog)}` : fog.item.id}</span>
							</span>
							<span class="text">{fog.item.title}</span>
							{#if fog.dismissed}
								<span class="reason">Dismissed: {fog.item.reason ?? 'no reason given'}</span>
							{/if}
						</div>
					{/each}
				{/each}
			</div>
		</div>
		<div class="controls">
			<ZoomControl
				zoom={shown.zoom}
				onzoomout={() => zoomStep(-1)}
				onzoomin={() => zoomStep(1)}
				onfit={zoomFit}
				onreset={zoomReset}
			/>
			<KeyToggle />
		</div>
	{/if}
</div>

<style>
	.frame {
		position: relative;
		flex: 1;
		min-height: 0;
		overflow: hidden;
		background: var(--canvas);
	}
	.frame.narrow {
		overflow: auto;
		background: var(--bg);
	}
	/* The canvas: the map moves inside it by transform, never by scrolling. */
	.canvas {
		position: absolute;
		inset: 0;
		overflow: hidden;
		overscroll-behavior: none;
		touch-action: none;
		outline: none;
	}
	/* Only keyboard focus rings the canvas: a 2 px ring inside its edge. */
	.canvas:focus-visible {
		outline: none;
	}
	.canvas.ring {
		box-shadow: inset 0 0 0 2px var(--accent);
	}
	/* The dot grid: one dot every 24 px of the map, moving and scaling with
	   the camera, drawn as one background rather than a node per dot. */
	.canvas::before {
		content: '';
		position: absolute;
		inset: 0;
		pointer-events: none;
		background-image: radial-gradient(circle, var(--line-2) 1px, transparent 1.5px);
		background-size: var(--dot-size) var(--dot-size);
		background-position: calc(var(--dot-x) - var(--dot-size) / 2)
			calc(var(--dot-y) - var(--dot-size) / 2);
		opacity: var(--dot-opacity);
	}
	.canvas.easing::before {
		transition:
			background-position var(--fast) var(--ease-out),
			background-size var(--fast) var(--ease-out);
	}
	.canvas.grab {
		cursor: grab;
	}
	.canvas.grabbing {
		cursor: grabbing;
		user-select: none;
	}
	.canvas.grab :global(*),
	.canvas.grabbing :global(*) {
		cursor: inherit;
	}
	.map {
		position: absolute;
		left: 0;
		top: 0;
		transform-origin: 0 0;
	}
	/* A gesture keeps the map on its own layer; at rest WebKit redraws it sharp. */
	.map.moving {
		will-change: transform;
	}
	.map.easing {
		transition: transform var(--fast) var(--ease-out);
	}
	/* The zoom control and the key's button, on the bottom gutter line. */
	.controls {
		position: absolute;
		left: var(--gutter);
		bottom: var(--gutter);
		display: flex;
		align-items: center;
		gap: var(--space-2);
	}
	.arrows {
		position: absolute;
		inset: 0 auto auto 0;
		overflow: visible;
		pointer-events: none;
	}
	.edge {
		fill: none;
		stroke: var(--text-3);
		stroke-width: 1.25;
		transition: opacity var(--fast) var(--ease-out);
	}
	.edge.done {
		stroke: var(--line-2);
	}
	.edge.lit {
		stroke: var(--text);
		stroke-width: 1.5;
	}
	.edge.faded {
		opacity: 0.4;
	}
	.tether {
		fill: none;
		stroke: var(--text-3);
		stroke-width: 1.25;
		stroke-dasharray: 2 3;
	}
	.lane-label {
		position: absolute;
		left: var(--gutter);
		right: var(--gutter);
		margin: 0;
		height: 24px;
		display: flex;
		align-items: center;
		gap: var(--space-2);
		border-bottom: 1px solid var(--line);
		font: 600 12px/16px var(--font-ui);
		color: var(--text-2);
	}
	.fog-card {
		position: absolute;
		display: flex;
		flex-direction: column;
		justify-content: center;
		gap: 2px;
		padding: 0 var(--space-3);
		border: 1px dashed var(--line-2);
		border-radius: var(--radius-card);
		color: var(--text-2);
	}
	.fog-card .top {
		display: flex;
		align-items: center;
		gap: 6px;
		font: var(--type-meta);
	}
	.fog-card .top :global(.icon) {
		color: var(--text-3);
	}
	.on {
		flex: none;
		margin-left: auto;
		font-family: var(--font-mono);
		color: var(--text-3);
	}
	.fog-card .text {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.fog-card.dismissed {
		color: var(--text-3);
		border-style: dotted;
	}
	.fog-card.dismissed .text {
		text-decoration: line-through;
		text-decoration-color: var(--line-2);
	}
	.reason {
		font: var(--type-meta);
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.fog-card:has(.reason) {
		gap: 0;
	}
	/* The list layout, for narrow windows. */
	.list {
		padding: var(--space-3) 0 var(--space-6);
		background: var(--bg);
	}
	.lane-head {
		display: flex;
		align-items: center;
		gap: var(--space-2);
		margin: var(--space-3) 0 0;
		padding: 0 var(--gutter);
		font: 600 12px/24px var(--font-ui);
		color: var(--text-2);
	}
	ol {
		list-style: none;
		margin: 0;
		padding: 0;
	}
	li {
		display: grid;
		grid-template-columns: 32px 16px minmax(0, 1fr);
		column-gap: var(--space-2);
		align-items: center;
		padding: var(--space-2) var(--gutter);
		border-bottom: 1px solid var(--line);
	}
	li .id {
		font: 400 12px/16px var(--font-mono);
		color: var(--text-3);
	}
	li a,
	li .text {
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
		text-decoration: none;
	}
	li .meta {
		grid-column: 3;
		font: var(--type-meta);
		color: var(--text-3);
	}
	li.you .meta {
		color: var(--accent);
	}
	li.dimmed {
		opacity: 0.35;
	}
	li.fog {
		color: var(--text-2);
	}
	li.fog :global(.icon) {
		color: var(--text-3);
	}
</style>
