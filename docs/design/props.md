# Props: one time, one hand

Asked for by the owner on 2026-12-29: many props are weak (the wheat, flowers, benches, a television like a flat screen); improve those, keep one style and
one period, add more that fit, and give one page on which every prop can be judged and sent back.

State: on the branch `props-redo`; not merged, not play-tested.

## The page

`bash tools/prop-page.sh` exports every prop (`world/propview`) and builds the page in `build/props/page`: turn a prop by dragging, compare it with how it was, mark it *keep* or
*redo* and write why. `tools/props/judged.json` says which are thought weak and why, and what was done. `tools/prop-views.txt` has places in the island where the towns' props stand
(`VIEWS=tools/prop-views.txt LIGHTS=day HOLD=90 bash tools/room-sheet.sh NAME`).

A prop is what stands, lies or hangs in the world. Buildings, vehicles, people, trees and what somebody holds in the hand are not, and have their own documents.

## Rules

The place and the time are those of [bleak.md](bleak.md): a village and a small town of the eastern bloc, furnished between 1965 and 1985, left not long ago.

1. **Nothing newer than 1985 and nothing American.** No flat screens, plastic wheelie bins, mailboxes with a flag, fire plugs, white pickets.
2. **State issue outside, home-made in the garden.** Streets have cast iron, concrete, bent tube and enamel plates, the same everywhere; gardens have boards, wire, buckets and whatever was at hand.
3. **One of a kind.** A bench is drawn once and used in the street, the garden, the square and at the ferry; only its colour and wear differ.
4. **Closed solids** (`solids.rs`): a board has a thickness, a tube is round, nothing is open from behind or below. No box where the thing is not a box.
5. **Dull colours, one accent**, no pure white and no black. Paint is chipped where hands and boots go.
6. **Plants are plants**: stalks, leaves, ears and heads, no gems and cones. Near ones move with the wind, far ones are a plain body of the same colour.
7. **Only the picture.** What stops a walker or a car, where loot lies and what the server knows stay as they are. A new prop either stands inside the shape that was there or
   is small enough to walk through.
8. A prop costs what it is worth: under 300 triangles for what stands in every street, under 100 for what lies in every room.
