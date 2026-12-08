<!--
	The app's frame: the sidebar beside the main column, which holds the
	toolbar and the current screen. Beside the main column, the sidebar is as
	wide as the person made it with its handle (SidebarResizer). Below 720 px
	of window width the sidebar leaves the layout and becomes a drawer over
	the main column, opened from the toolbar's Menu button
	(desktop-layout-linux FR-004, FR-005); while it's open the main column is
	inert, so Tab stays in the drawer.
-->
<script lang="ts">
	import type { Snippet } from 'svelte';
	import { drawer } from '$lib/nav/drawer.svelte';
	import { shownSidebarWidth } from './sidebar-width.svelte';

	let { sidebar, toolbar, children }: { sidebar: Snippet; toolbar: Snippet; children: Snippet } =
		$props();

	/**
	 * Keeps Tab in the open drawer, as a modal does (FR-005): Tab and
	 * Shift+Tab move through the drawer's own controls and wrap at its ends.
	 * The drawer moves focus itself, because macOS WebKit's Tab skips links
	 * and buttons unless the person turned keyboard navigation on, which
	 * would send focus out of the drawer to the page behind it.
	 */
	function keepFocus(event: KeyboardEvent) {
		if (!drawer.open || event.key !== 'Tab') return;
		const controls = [
			...(event.currentTarget as HTMLElement).querySelectorAll<HTMLElement>(
				'a[href], button:not(:disabled), input:not(:disabled), select, textarea, [tabindex="0"]'
			)
		];
		if (controls.length === 0) return;
		event.preventDefault();
		const at = controls.indexOf(document.activeElement as HTMLElement);
		const step = event.shiftKey ? -1 : 1;
		const next = at === -1 ? (event.shiftKey ? controls.length - 1 : 0) : at + step;
		controls[(next + controls.length) % controls.length].focus();
	}
</script>

<div class={['app', { open: drawer.open }]} style:--sidebar-width="{shownSidebarWidth()}px">
	<!-- While it's open, the drawer is a modal dialog named Sidebar, and it
	     keeps Tab inside itself; beside the main column it's just the
	     sidebar's frame. -->
	<div
		class="drawer"
		role={drawer.open ? 'dialog' : undefined}
		aria-modal={drawer.open ? 'true' : undefined}
		aria-label={drawer.open ? 'Sidebar' : undefined}
		onkeydown={keepFocus}
	>
		{@render sidebar()}
	</div>
	{#if drawer.open}
		<!-- A click outside the drawer closes it; Esc and the drawer's Menu
		     button do the same from the keyboard. -->
		<div class="scrim" aria-hidden="true" onclick={() => drawer.close(true)}></div>
	{/if}
	<main class="main" inert={drawer.open}>
		{@render toolbar()}
		<div class="screen" data-screen>
			{@render children()}
		</div>
	</main>
</div>

<style>
	.app {
		/* Where the toolbar's first control starts: the gutter, or on macOS,
		   with the sidebar away, past the traffic lights. */
		--toolbar-start: var(--gutter);
		/* The sidebar's resize handle sits on its edge, from the app's corner. */
		position: relative;
		display: grid;
		grid-template-columns: var(--sidebar-width, var(--sidebar)) minmax(0, 1fr);
		height: 100vh;
		overflow: hidden;
	}
	.drawer {
		display: flex;
		flex-direction: column;
		min-height: 0;
	}
	.drawer > :global(*) {
		flex: 1;
	}
	.main {
		display: flex;
		flex-direction: column;
		min-width: 0;
		min-height: 0;
		background: var(--bg);
	}
	.screen {
		flex: 1;
		min-height: 0;
		display: flex;
		flex-direction: column;
		overflow: hidden;
	}
	.scrim {
		position: fixed;
		inset: 0;
		z-index: 40;
		background: var(--scrim);
	}
	/* The breakpoint is DRAWER_QUERY in drawer.svelte.ts: keep them equal. */
	@media (max-width: 719.98px) {
		.app {
			grid-template-columns: minmax(0, 1fr);
		}
		:global(:root[data-platform='macos']) .app {
			--toolbar-start: var(--lights);
		}
		.drawer {
			position: fixed;
			inset: 0 auto 0 0;
			z-index: 45;
			width: min(var(--sidebar), 100vw - var(--space-7));
			transform: translateX(-100%);
			visibility: hidden;
			/* Closing, it stays visible until the slide ends, then hides. */
			transition:
				transform var(--fast) var(--ease-out),
				visibility 0s linear var(--fast);
		}
		/* Opening, it's visible at once, so Open reference can take focus in
		   the same frame, while the drawer slides in. */
		.open .drawer {
			transform: none;
			visibility: visible;
			transition-delay: 0s;
		}
	}
</style>
