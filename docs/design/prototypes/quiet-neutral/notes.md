# OR Notes desktop prototypes: rationale

Throwaway static HTML. Every page is a 1440 × 900 window built from the real `or-notes` dogfood export, so titles, IDs, statuses, links, and ages are real. The snapshot time is 28 Nov 2026, 23:34 UTC.

What is invented, so the screens have something to show:

- e30 and e23 are set to `asked` (needs you). In the live data they were answered later.
- The human notes are new. They use Simplified Technical English.
- The fog item on e4 is invented. So is the one dismissed fog item that the toggle hides.
- The workspaces `skills`, `hexsis-site`, and `reading-list` are invented, along with `skills`' entry s9.

All three treatments share the same content, geometry, and icon set: one 24-unit grid drawn at 16 px with a 1.6 stroke, and seven status glyphs on a 16-unit grid. A status always shows as a glyph shape and a word, so it never relies on colour alone. The differences between the treatments are the visual system, not the information.

## Shared structure

- **Alignment.** Every main-column element (breadcrumb, title, view tabs, filters, the ID column, and map cards) starts on one 24 px gutter. In B, the panel edge sits on the gutter and its content is inset 16 px.
- **One column template per view.** The column header, the Waiting on you rows, and every group's rows share one `grid-template-columns`, so ID, Status, Workflow, Session, and Changed line up down the whole list. Changed is right-aligned.
- **Numbers.** Every number uses tabular numerals.
- **Human note first.** On entry detail, the human note comes first: the ask, then what it is, why it needs you, the options, and the recommendation. A footer says where to answer, because the app is read-only. Agent notes are collapsed below it. Versions sit in the right column, with "Compare with previous".
- **Map.** The columns are "blocked by" depth (FR-006). Done entries collapse to compact dimmed rows. Fog sits beside the entry it's attached to. A key panel explains the states. The filter bar's toggle hides dismissed fog by default.

## A · Quiet neutral

- **Type:** Hanken Grotesk for the UI. Fragment Mono for IDs, paths, and references.
- **Sizes:** 13/20 base, 12/16 meta, 15/20 card names, 20/28 titles. The human note is 14/22, with a 16/24 lead.
- **Colour:** warm greys with one accent: vermilion `#c83c0c` in light, `#ff7a4a` in dark. The accent appears only for "needs you", the Waiting on you badge, and focus. The current view and selection use the text colour.
- **Spacing:** 4 · 8 · 12 · 16 · 24 · 32 · 48. List rows are 40 px. Hairline rules, no shadows. Radius is 6 on controls and 8 on cards.
- **Why it's functional:** nothing competes with the one colour, so everything that needs you shows at a glance, even in a long list. Hairlines keep the columns readable at a high density.

## B · Soft depth

- **Type:** Manrope for the UI, set slightly heavier (500 to 700). JetBrains Mono for IDs and paths.
- **Sizes:** row titles are 14/20, and the human note's lead is 18/26.
- **Colour:** a faint violet and blue radial field behind everything. White surfaces in light; ink-blue surfaces in dark.
  - "Needs you" is one violet-to-blue gradient, used for the badge, the "Needs you" chip, and the "Note for you" chip.
  - The Waiting on you panel and the human note get a gradient wash.
  - The other states are soft tinted pills.
- **Spacing:** 4 · 8 · 12 · 16 · 20 · 24 · 32 · 48. Rows are 44 px.
  - Each group is its own panel. Elevation separates things, not lines, and each surface declares depth once (shadow only, no border).
  - Radius is 9 on controls and 14 to 16 on panels.
- **Why it's functional:** each panel is one status group or one task, so where one ends and the next begins is easy to see. The gradient appears only where the human must act, so it reads as the signal, not as decoration.

## C · Vivid accent (dark first)

- **Type:** IBM Plex Sans for prose and titles. IBM Plex Mono for all metadata: IDs, statuses, workflows, sessions, ages, and the query bar.
- **Colour:** near-black surfaces with an acid-lime signal, `#c6f432`, used only for "needs you" and focus. Other states use low-chroma hues: blue for in progress, amber for waiting, coral for blocked.
  - The light variant keeps lime as a fill under dark ink, and uses a deep olive `#3b6400` where lime would be text.
- **Spacing:** 4 · 8 · 12 · 16 · 24 · 32. Rows are 36 px. Radius is 4 to 6 only. No shadows, and no glow.
- **Structure:** an icon rail plus a workspace sidebar that nests the open sessions. A command field (⌘L) sits in the top bar. The filter bar reads as the reference query it produces, with the `ornotes://` reference shown at its end.
- **Why it's functional:** it fits the most rows on screen and is keyboard-forward. The lime is so rare that one lime mark anywhere on screen means "you".

## Things the owner may want to decide

- **Gradients:** B shows the tasteful version: a background field plus one gradient that means "needs you". A and C show the app without any.
- **Neon:** C shows neon as a state signal on dark. It holds up in light only as a fill, never as text.
- **Real data makes a shallow map.** Most top-level entries have no "blocked by" link, so the session map is mostly one column. The map will earn its place on an entry's own map, or once agents record more blockers.
- **"Waiting on you" shows twice in the list:** in its own section and in the Waiting group. This follows FR-005 and FR-015. Hiding needs-you entries from the Waiting group is an option.
