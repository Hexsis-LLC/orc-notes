# Brand Assets

The Orc Notes mascot, app icon, and wordmark: concept C, Lookout, an orc peering over the note it holds, which the owner picked on 2026-11-29 ([decision](../../product-decisions.md#use-concept-c-lookout-as-the-orc-notes-mascot-and-app-icon)). The app carries the name Orc Notes since the rename ([decision](../../product-decisions.md#rename-or-notes-to-orc-notes)). Use these files; don't redraw the mark.

## Files

| File                                      | What it is                                                                                                                                | Use it for                                                                     |
| ----------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------ |
| `icon-light.svg`, `icon-dark.svg`         | The macOS app icon on Apple's 1024 grid: an 824-unit rounded square 100 units in, its shadow, and the mark as a layer with its own shadow | The master for the app's icons, and any picture of the app icon                |
| `icon-32.svg`, `icon-16.svg`              | The light icon redrawn on a 32 and a 16 px grid: no brows, fewer fingers, one line or none, heavier shapes on whole pixels                | The `.icns`'s 16 and 32 px images only; never scale them up                    |
| `menu-bar.svg`                            | `icon-32.svg`'s hand-tuned mark without the icon's square, as a template: its ink opaque and its cut-outs transparent                     | The macOS menu bar item's template image only                                  |
| `mark-light.svg`, `mark-dark.svg`         | The mark alone, on a transparent square: dark ink for light backgrounds, light ink for dark ones                                          | Anywhere the mascot appears without the icon's square: docs, the site, avatars |
| `wordmark-light.svg`, `wordmark-dark.svg` | The mark beside "Orc Notes" in Hanken Grotesk at weight 650, tracked −2%, the text outlined                                               | Headers and anywhere the name is shown with the mark                           |
| `fonts/hanken-grotesk-OFL.txt`            | Hanken Grotesk's SIL Open Font License                                                                                                    | Keep it beside any artwork set in Hanken Grotesk, including the wordmarks      |

## Colour

The quiet neutral palette, as in [desktop-app.md](../desktop-app.md#colour): ink `#1b1b19` on light and `#ededea` on dark, the note and cut-outs in the background's colour, and the vermilion accent (`#c83c0c` on light, `#ff7a4a` on dark) only on the note's one dot, the entry that needs you. Don't add colour to the mark.

## Use

- Keep clear space around the mark of at least a quarter of its width, and around the wordmark of at least the mark's width.
- Don't show the mark below 16 px. At 16 and 32 px, use the app icon's hand-tuned files.
- Don't stretch, rotate, outline, recolour, or add effects to the mark or the wordmark, and don't set "Orc Notes" in another face beside the mark.

## The app's icons

The app's bundle icons in `apps/desktop/src-tauri/icons/` come from these files:

- `icon.icns` holds every size from 16 to 1024 px: `icon-16.svg` and `icon-32.svg` for 16 px, 16 px at 2×, and 32 px, and `icon-light.svg` rendered by `pnpm tauri icon` for 64 px and up, packed with `iconutil`.
- `32x32.png` is `icon-32.svg`; `128x128.png`, `128x128@2x.png`, and `icon.png` come from `pnpm tauri icon icon-light.svg`.
- `Icon.icon` is the Icon Composer file for macOS 26 and later: the mark as one layer, light and dark (`Assets/mark-light.svg` and `mark-dark.svg`), on a light or dark fill, which Tauri's bundler compiles into `Assets.car` with `actool` from Xcode 26 or later. Each default is the first, appearance-less entry of its specialization list, since `actool` drops a dark variant written beside a separate `fill` or `image-name`. macOS 13 to 25 use `icon.icns`, with its hand-tuned small images; macOS 26 and later scale the one Icon Composer vector to every size, and show its dark variant when System Settings › Appearance › Icon & widget style is Dark.

The macOS menu bar item's image, `menu-bar-template.png`, is `menu-bar.svg` rendered 36 px square, for the menu bar's 18 pt at 2×, on a transparent background in headless Chromium: run `node scripts/render-menu-bar-icon.mjs` from `apps/desktop`. macOS draws it as a template, using only its alpha, in the menu bar's own colour in light, dark, and tinted menu bars, so it never carries the accent. Its dot is ink, as every part of a template is.

To change the icon, change these masters, then regenerate every file above the same way, and check a built bundle in Finder at 16, 32, and 128 px in light and dark.
