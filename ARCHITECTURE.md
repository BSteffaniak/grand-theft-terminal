# Street elevations and roof walks

The exterior compiler is `src/world/architecture.rs`, included by `view.rs`. There are two inputs: twelve individually composed elevations in `data/buildings/heroes.json` and an indexed infill proposal accepted as `data/buildings/infill.txt`. Both ship in the executable. The compiler only emits geometry for houses in the existing view query. There is no runtime city generation step for the **choice of exterior**.

## Walking review

All twelve face −Z. Approach from the rail side along +Z, starting near `(X, 15)`. The door is at `(X, 18)`. The front room leads through to the central hall at Z=27. The west stair at X−10 ascends toward +Z; return along X−6 between flights. The east lift at X+9 stops on the top indoor floor, not the roof. First Rise still has the opening apartment upstairs and the bakery downstairs. The market is on the roof at `(504, 21)`.

| District | X | ID | Form to check from the street |
|---|---:|---|---|
| Switchback | 104 | Alley | Offset half-storey wings, stepped awnings |
| Switchback | 24 | FirstRise | Broad oven return at left, narrow return at right, apartment balconies |
| Switchback | −56 | Gallery | U-shaped canopy, deep gallery ends |
| Switchback | 184 | Gardens | Four diminishing gables, rising planter ledges |
| Salt Exchange | −456 | Hall | Faceted arch around a raised clerestory |
| Salt Exchange | −376 | Ice | Three long sawteeth with vertical lights |
| Salt Exchange | −536 | Silo | Ten-sided drum, winding fins |
| Salt Exchange | −296 | Customs | Four retreating bays below a diagonal cornice |
| High Lantern | 504 | Market | Stepped side wings, framing the open market and its existing observatory |
| High Lantern | 424 | Hotel | Steep asymmetric peak and blade wall |
| High Lantern | 584 | School | Opposing shed pitches around an open terrace |
| High Lantern | 664 | Spiral | Sloping front and side decks, offset lookout |

**Coverage for every row:** automated street entry, stair ascent to roof, descent and street exit; distinct front elevation envelope without color, signs or plant; far geometry retained in the close model. Manual four-view monochrome review, street and interior BMUX captures, and player recognition tests are pending for all twelve. The envelope test samples the highest projected edge in each metre, not the filled silhouette or an image similarity score.

## Editing and proposals

- `id` is the stable design key. Edit the parcel centre `x,z`, `rise` and `span` (metres, design-specific), and `use` in the JSON. Coordinates must resolve to a real `House`. Change the corresponding `Design` arm to recompose its parts. The JSON takes precedence over infill. Rebuild after edits.
- The infill file has 100 LF-terminated rows (cell Z −50…49), with 124 space-separated cells per row (cell X −62…61). Each cell has four pairs in local `(24,27) (56,27) (24,53) (56,53)` order. Empty lots reserve their slots. For example, `A0D4B1F3` assigns a gable to the first slot. A–H select gable, paired parapets, offset ridge, side tower, shed, broad ridge, steps, or penthouse. A hex digit selects handedness and proportions. Edit pairs in place; don't wrap the lines.
- `python3 data/buildings/propose.py | diff -u data/buildings/infill.txt -` previews deterministic v1 proposals against accepted edits. The tool only writes stdout; selectively apply changes. A clean baseline gives no diff. It never updates heroes. No Python dependency at runtime.
- Run `cargo test --offline world -- --nocapture` to recount parcels, check all 128 codes are represented, verify rotated bounds and routes, and exercise the existing streaming budget. The architecture layer keeps its main shapes across 24 m and 95 m; at distance it omits bay glazing and silo fins. The view still culls at 110 m indoors or 160 m outside.

## Limits

The tested terrain snapshot had 34,249 houses: **34,237 generated-only infill parcels** remain without individual design review. The map covers possible slots, not a replacement for terrain ownership, foundations, occupancy or floor counts. The common 24 × 18 m playable core, internal room plan, locks, stairs and collisions still come from `world.rs`. Terraces, galleries, the spiral, drum and split levels describe exterior forms, not extra playable routes. New work stays outside that core or above roof headroom. The existing roof plant uses its shared collision rectangle. Attraction props remain in `places.rs` and are not part of the exterior clearance test. No new canal, train alignment, road fork, service entrance, editor, hot reload or pack manifest is implied.
