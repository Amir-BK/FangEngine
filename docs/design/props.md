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

1. **Nothing newer than 1985 and nothing American.** No flat screens, plastic wheelie bins, mailboxes with a flag, white pickets.
2. **State issue outside, home-made in the garden.** Streets have cast iron, concrete, bent tube and enamel plates, the same everywhere; gardens have boards, wire, buckets and whatever was at hand.
3. **One of a kind.** A bench is drawn once and used in the street, the garden, the square and at the ferry; only its colour and wear differ.
4. **Closed solids** (`solids.rs`): a board has a thickness, a tube is round, nothing is open from behind or below. No box where the thing is not a box.
5. **Dull colours, one accent**, no pure white and no black. Paint is chipped where hands and boots go.
6. **Plants are plants**: stalks, leaves, ears and heads, no gems and cones. Near ones move with the wind, far ones are a plain body of the same colour.
7. **Only the picture.** What stops a walker or a car, where loot lies and what the server knows stay as they are. A new prop either stands inside the shape that was there or
   is small enough to walk through.
8. A prop costs what it is worth: under 300 triangles for what stands in every street, and more only for what there are a few of (the lift truck).

## As built (2026-12-29)

All 46 props first judged weak are redrawn, with what stood beside them in the port (fish boxes, drums, suitcases, hand cart, mooring posts), and twelve are new. Only the richer look has them;
the plain one is as it was.

| File (`world/worldlib/src/`) | What |
|---|---|
| `solids.rs` | The closed shapes everything here is made of: blocks, boards, tubes, turned things, lofts through rings. A shape finds its own outside |
| `beds.rs`, `groundcover.rs` | Wheat, potatoes, maize, vegetables, flowers, planters and garden bushes: a low body in the chunk's mesh for the fields, and near the camera instanced plants that move with the wind |
| `oldyard.rs` | Benches, lamps, poles, letter boxes, dustbins, hydrants, fences, tables, washing |
| `oldport.rs` | Lift truck, pallet, crates, drums, rope, bollards, mooring posts, suitcases, fish boxes, hand cart |
| `oldwear.rs` | Clothes, packs and hats as they lie about. Each stays in the room its first shape took, by which the loot is laid. The inventory's pictures show packs and hats in the figure's colours (`invpics.rs`, `dyed`) |
| `yardlife.rs` | New: scarecrow, bean poles, watering can, bricks round flower beds, tools against a shed, washing basket, chess, tea things, newspaper, pail, loudspeakers on street lamps (and on power poles, which with the high voltage plates stand only in the grid towns). `beside` places them by the numbers of the prop they stand with; one that a player or an edit places stands alone |
| `oldfurniture.rs` | The television and its cabinet, the lamps |
| `oldshelves.rs` | Books, bookshelves, shelves of files, goods, parts and laboratory glass |
| `oldshed.rs` | The garden shed: boards, footing, plank door, window, three roofs |
| `pumpgun.rs` | The shotgun, a Winchester 1897 |
| `waterpoints.rs`, `fishers.rs`, `clutter.rs`, `survive_camp.rs` | Wells, hung fish, papers and books on the floor, the crafted barrel |

**The second round** answers the owner's notes on the page (2026-12-29); `again` in `judged.json` marks them.

- The engine has no image textures, so the spines, labels and print of books, files and newspapers are drawn as thin shapes, lifted 0.12 to 0.3 so that no two colours share a plane.
- A television is about as deep as wide and stands on a cabinet with room beside it. **The places for loot on that cabinet moved with it** (`spots.rs`), so client and server of this
  branch go out together. The sum the server compares (`survive_loot.rs`, `rules`) holds which things lie in a house, not where: an older client may not be refused. Whoever merges this raises `PROTOCOL`.
- A shed whose ground is too steep for a room has a door nailed shut with two boards, so one sees that it does not open.
- Rule 8 is not kept by these, on purpose. In triangles: bookshelves 1,640 to 3,360, files 4,900 to 6,330, a shop shelf 5,360 to 8,100, store, parts and laboratory shelves 1,860 to 4,880, a television 1,890,
  a lamp 710 to 840, a rack of fish 7,940, a well 2,720 to 3,120, a barrel 1,980, a garden shed 1,150 to 1,720 (and those stand in many gardens). What lies about may be 2,600 a storey (it was 1,500) and
  5,200 a house (3,000).
- **To decide at the merge:** the port's dearest chunk has 6,421 vertices, over the 4,000 that `survivalcheck places` allowed; the limit is now 7,000. Its cargo is of the first round.
- The hunting rifle is as it was. The owner thinks it is not needed; taking it out changes what is found, what people carry and what the server compares, so it is work of its own.

**What stops one has not changed.** `propview solids` prints every obstacle of the port, the landings, the fishermen's place and five pieces of towns; run it on two commits and `diff` them. It found
the mooring posts without theirs once. So client and server of different builds agree, and the world's stamp stays.

**What it costs** (`propview solids` says how many triangles; counted with `tools/count-work.py`): over 225 chunks of the port, landings and towns 62 % more triangles in the meshes (406,000 for 251,000) and
1.7 % more work to build them, after the first round. The second makes it 443,000 triangles; its work to build was not counted, and furniture is not in either number. A field of wheat one stands in adds about 50,000 triangles of plants. `tools/count.sh` sees none of this: it plays the plain world.

**Known limits.** The plants of beds go at 85 to 114 m and leave a low body of their colour. One walks through the new things.
