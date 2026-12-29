# The interface: words, panels, the menu

What is on the screen over the world: the play screen, the bag, the craft list, the map, the menu, the screen after death. The look was
chosen from mockups by the owner on 2026-12-29: retro pixel letters stay, everything about them is calmer.

## Rules

- **Colours** come from `world/worldvk/src/ink.rs` and nowhere else: white for what counts, two greys for the rest, a dark plate under words, and
  red only for what has gone wrong (nearly no health, a stall, nobody answers). No yellow, green, amber or blue words or boxes.
- **What is chosen is turned round:** dark words on white. Nothing else has a filled box in a strong colour.
- **One size of words** on a screen (`screen::size(14 * u)`: 2 at 720 lines, 3 at 1080). Larger only are a page's title and the rounds in the gun
  (`ink::big`).
- **Sentence case, no brackets, no arrows round a value.** A key is white and what it does grey: "E take". No box round the key.
- **One line of prompts,** just over the hotbar, and only what can be done now.
- What keeps its own colours: the dials in vehicles (`dash.rs`), the map's ground, its markers and a round's circle, the plans of a house in the world.

## The letters

`Gpu::hud_words(x, y, size, colour, alpha, text)` in `fangvk` draws X11's misc-fixed (public domain; `fangvk/src/faces.rs`, three cuts, generated) at a
whole number of pixels, proportional, with a thin dark rim. `size` is that of the older `hud_label`: capitals stand in a box 7 x `size` high.
`hud_label` and `hud_text` are as they were, for programs that use them.

## Where things are

| Screen | File |
|---|---|
| the hour, the task, bars, hotbar, prompts, after death | `survhud_draw.rs`, `screen.rs` |
| the bag: what lies around, the body's places, the bag's grids, the craft list | `worldlib/invwin.rs` (where), `invdraw.rs`, `craftdraw.rs`, `fortifydraw.rs` (how) |
| the launcher and the menu in a game | `menu.rs` |
| the map | `map.rs` |

**The bag's window** has four columns: around you, the body's places on both sides of the figure, the bag, and what can be made. The log line "layout"
(`FANG_SURVHUD_LOG=1`) says where each part is; `tools/check-survhud.sh` aims by it.

**The menu** has a dark column at the left. In the launcher it holds the ways to play, and Enter or a click plays one (Online opens its servers); then
Character, Settings, Quit. In a game: Resume, the pages of settings, Character, back to the launcher, Quit. A page's rows stand in a second column:
Enter, Right or Tab goes in, Tab comes back. `Menu::rows` says what is shown, `Layout` where; the checks press rows by their place, so a new row is
also one more key press in `tools/check-menu.sh` and `tools/check-web-menu.mjs`.
