<!--
	A keyboard shortcut hint, drawn as macOS draws one in a menu: the system
	font, which has the ⌃ ⌥ ⇧ ⌘ glyphs, each modifier and key as its own glyph
	at the same size and baseline, in macOS's order, tightly spaced. The app's
	fonts have no modifier glyphs, so a hint never uses them. On Linux and
	Windows it reads as text, "Ctrl+L", as their apps show shortcuts.
-->
<script lang="ts">
	import type { Platform } from '$lib/api/types';
	import { currentPlatform, usesCtrl } from '$lib/platform';
	import { shortcutGlyphs, shortcutName } from './shortcut';

	let {
		keys,
		hidden = true,
		platform = currentPlatform()
	}: { keys: string; hidden?: boolean; platform?: Platform } = $props();

	let glyphs = $derived(shortcutGlyphs(keys, platform));
	let separator = $derived(usesCtrl(platform) ? '+' : '');
</script>

<kbd
	class="shortcut"
	aria-hidden={hidden ? 'true' : undefined}
	aria-label={hidden ? undefined : shortcutName(keys, platform)}
>
	{#each glyphs as glyph, i (i)}{#if i > 0}{separator}{/if}<span class="key">{glyph}</span>{/each}
</kbd>

<style>
	.shortcut {
		display: inline-flex;
		align-items: center;
		gap: 0;
		font-family: -apple-system, BlinkMacSystemFont, system-ui, sans-serif;
		font-size: 12px;
		font-weight: 400;
		line-height: 16px;
		letter-spacing: 0;
		color: var(--text-3);
		white-space: nowrap;
	}
	/* As tight as a menu's: the glyphs' own side bearings space them. */
	.key {
		display: inline-block;
	}
</style>
