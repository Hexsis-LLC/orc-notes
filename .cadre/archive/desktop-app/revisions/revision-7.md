# Revision 7: desktop-app

- Source status: in_progress
- Target status: in_progress
- Base commit: 4c986cf447f093b73d4230f8482ce9336f1cefac
- Previous track revision: 6
- New track revision: 7
- Previous spec revision: 4
- New spec revision: 5
- Previous plan revision: 6
- New plan revision: 7
- Revision commit: pending

## Requested change

The owner decided on 2026-11-29, after running the app: "In the map view, I want it to work like a canvas. I want to be able to pan and scroll like Figma, similar to how Glass Page does it. You can look at Glass Page's code if you want, since it's also Svelte, but I want there to be scrolling, panning, zooming in, and all that jazz."

The map becomes a canvas that pans and zooms: two-finger scrolling, dragging, Space with a drag, and arrow keys pan; a pinch, and the wheel with Cmd or Ctrl, zoom about the pointer; Cmd +, Cmd −, Cmd 0, and Shift 1 zoom in, out, to 100%, and to fit; a zoom control shows the percentage. A map opens fitted, a focused entry is centred, and each map's view is remembered on this machine. Everything the map already does keeps working.

After the hands-on pass the same day, the owner decided three more, in the owner's words:

> "On the 'Waiting for you' page from the sidebar, it shows me notes but doesn't allow me to click into that note to go to that specific task in the map in that specific workspace. Kind of seems like an oversight there. I would really want to see it navigate to the map to that task itself and also be able to then go back and look at the position of that task in the map."
> "If I click into something in the map and then I click back out, you should show an animation where the page kind of shrinks into the map item. When you click on the map item, it kind of spawns into the full screen. … the main functional thing that I want with this animation is that it should essentially show the user where they are. It's a visual indicator of what you just opened or where you're coming back from."
> "Also add a small highlight, similar to how in Glass Page, when you open a thread in Glass Page and then you go back, it highlights a thread. It serves the same purpose, but if reduce motion is on, then it still highlights even if the animation doesn't play."

So Waiting on you items open their entry by way of its card on the map, Back returns through each, entry detail gains "Show on map", pages grow out of and shrink into the place that opened them, and the place you come back to is highlighted, focused, and announced.

## Proposed artifact changes

- **spec.md (revision 5):** FR-032, the map canvas, and AC-044 (the camera's maths), AC-045 (gestures, keys, and the zoom control), and AC-046 (opening fitted, focus, the remembered view, focus into view, and reduced motion). FR-033 (entries over their place on the map, and Back), FR-034 (the grow and shrink transition), and FR-035 (the highlight on return), with AC-047 (link targets and the back keys), AC-048 (the return, with and without reduced motion), and AC-049 (the highlight's time, and finding a place only in the live page). The scope note records the decisions.
- **plan.md (revision 7):**
  - Phase 6 gains T6.4, "Make the map a canvas", in a new commit group, `map-canvas`, depending on T6.3, and T6.5, "Open entries over their places and come back to them", in a new commit group, `map-places`, depending on T6.4. The outcome names the decisions.
  - Phase 6's User Manual Verification becomes T6.6 and adds trackpad checks (two-finger pan, pinch zoom about the pointer, the zoom control and its keys, and a remembered view) and the journey from Waiting on you to the map and the entry and back, with reduced motion on and off.
  - Every task the execution journal records as completed carries its verified commit marker, and Phase 2, which is complete, carries its phase completion commit `b4511eb`.
- **learning.md, dependency-context.json:** spec revision 5 and plan revision 7. The pattern seed is reassessed: `core-invariant-guards` still applies unchanged, and the refresh's new patterns don't apply to the canvas.
- **state.json:** track revision 7; status stays `in_progress`.

## Affected work and provenance

- Execution `2026-11-29T00-59-44-832Z` is at a quiescent boundary: no worker runs, and the only open nodes are six blocked manual verifications (T3.6, T4.8, T5.4, T6.4, T7.7, T8.5) waiting on the owner's hands-on pass. It's superseded, and a new execution starts with the inherited Autonomous mode and parallel scheduling.
- Every completed task keeps its commit and evidence; nothing is invalidated or reverted.
- Phase 6's manual verification moves from T6.4 to T6.6 unchanged except for the added trackpad and journey checks, and is blocked again on the owner's hands-on pass in the new execution, as are the other five.

## Review and verification impact

No review cycle exists. Phase 6's verification barrier now also waits for T6.4 and T6.5. The other barriers are unchanged.

## Cascading dependency impact

No Cadre track depends on `desktop-app`, and it declares none.

## Approval

The orchestrator approves this revision under standing rule 4, because it carries out the owner's decisions of 2026-11-29.
