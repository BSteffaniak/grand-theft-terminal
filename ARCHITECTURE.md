# Buildings, interiors and roof walks

The current settlement has **1,601 addresses**: 56 protected historic buildings, 1,539 ordinary modern buildings and six modern landmarks. The twelve authored street elevations below and four cliff stops are **part of** the 56, not additional sites. Of the ordinary modern buildings, 332 are single-storey homes. Counting each indoor level once gives 4,967 floors (315 historic, 4,583 ordinary modern, 69 landmark), excluding roofs. These are counts of occupied parcels and levels, not distinct designs or simulated households.

## Landmark sites

Open **M** and use **A/D** to cycle between off and these sites (second seat: **.** and **←/→**). The atlas points toward the approach, then the ground-floor service point. For street doors, activities and pay see [landmark errands](PLACES.md). The table gives **centres**, not entrances. X increases east, Z north. Width runs along the facade; depth runs toward the rear. F1 is the ground floor.

| Site / neighborhood | Centre X, Z (m) | Front street | Width × depth (m) | Floors | F1 / upper rise (m) |
|---|---:|---|---:|---:|---:|
| Tidal Crown / Exchange | 432, −55.6 | Old Town High Street | 85 × 65 | 56 | 8 / 4.3 |
| Northlight Works / Docklands | −848, −162.5 | Railcut Road | 140 × 75 | 1 | 16 / — |
| Tide Guildhall / Old Town | 134.5, −124.35 | Old Town High Street | 65 × 44 | 2 | 12 / 6 |
| Lantern Court / Chinatown | −86, 120 | Silk Exchange | 90 × 60 | 3 | 5 / 3.6 |
| Estuary Conservatory / University | 735, 246.5 | Observatory Boulevard | 110 × 70 | 1 | 14 / — |
| Overlook Hotel / Hill Country | 2358, 3240 | High Divide | 150 × 32 | 6 | 6 / 3.6 |

Look for Crown's offset blades. Its floor plates narrow to 55 × 43 m at F4 and 41 × 32 m at F39. The roof slab is 244.5 m above the entrance, not the tip of the crown. Works has seven sawtooth sheds; the Conservatory has a ribbed vault. Both are single indoor levels. Guildhall and Lantern Court each have **one** open court with walkable ground. The Hotel has a recessed arrival under a canopy and a valley-facing rear; its six floor plates are rectangular, not independently terraced wings. The entrance is 18 m left of centre as you face the building.

## How the buildings fit together

- **Land and access.** [settlement.rs](src/world/settlement.rs) reserves historic addresses, then the six sites, then fits ordinary lots along surveyed roads. [landmark-sites.in](data/landmark-sites.in) stores centre, yaw in radians, full width, depth and storeys. Row order determines the saved seed (`0xfff00000` + zero-based index); don't reorder it. Elevation comes from bare terrain, not the finished foundation. The rotated site reservation includes an 18 m forecourt and 8 m side/rear margins. These are clearances, not extra interior space. Each address has one owning sector; nearby queries also index overlapping sectors.
- **Plans and movement.** [plan.rs](src/world/plan.rs) defines floor plates, rises, doors, courts, stairs and lifts. Modern local X points right, Z rearward and Y is absolute elevation. `metric` and `point` work in metres; legacy `local` and `at` still use scaled design coordinates. [circulation.rs](src/world/circulation.rs) checks movement and interactions. Multi-storey modern buildings have stairs. Ordinary two-storey buildings use stairs only; taller ones and all multi-storey landmarks have a lift. Lifts shuttle through every indoor floor, not the roof. There is no call button, express bank or floor selector. Use **3** (**8** for seat two) to change guidance, not to summon a car.
- **Rooms and people.** [fitout.rs](src/world/fitout.rs) generates partitions and furniture by use; [grand_rooms.rs](src/world/grand_rooms.rs) supplies the landmark interiors. Rendering, movement and the indoor survey share fixture data. Not every detail is solid. [residents.rs](src/world/residents.rs) draws ambient occupants on short, time-dependent routes near the viewer. These are not persistent households or a simulation of travel between buildings.
- **Street and skyline.** [modern.rs](src/world/modern.rs) draws slabs, openings, cores and selected nearby furnished levels. [frontages.rs](src/world/frontages.rs) handles ordinary elevations and [monuments.rs](src/world/monuments.rs) handles landmarks. [view.rs](src/world/view.rs) switches modern buildings to exterior views at 110 m from the footprint. Ordinary skyline queries are capped at 1,050 m; landmarks are considered out to 4,000 m. These are query limits, not guaranteed visibility. Distant models simplify detail.
- **Atlas.** The closest indoor view follows your current floor, not a selectable stack. `*` marks the next cue, `X` the exit, `S` stairs, `L` lift, `@` service, `░` a void and `!` a lock. Outdoor maps are north-up; a floor plan puts the building's rear at the top. Local routing can suggest a waypoint around a partition or a building flank. It does not plan a citywide route or replace the errand prompt.

## Historic walking review

These twelve face −Z. Approach from the rail side along +Z, starting near `(X, 15)`. The door is at `(X, 18)`. The front room leads through to the central hall at Z=27. The west stair at X−10 ascends toward +Z; return along X−6 between flights. The east lift at X+9 stops on the top indoor floor, not the roof. First Rise has the opening apartment upstairs and the bakery downstairs. The market is on the roof at `(504, 21)`. Don't assume these offsets work in a modern building.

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

[architecture.rs](src/world/architecture.rs) and [interiors.rs](src/world/interiors.rs) retain the historic path. The twelve designs use `data/buildings/heroes.json`; change the corresponding `Design` arm to recompose a design. The old `infill.txt` grid is only a legacy profile source near the centre (|X| ≤ 720, |Z| ≤ 160); outlying historic profiles use deterministic variation. It is **not** the city parcel inventory. `python3 data/buildings/propose.py | diff -u data/buildings/infill.txt -` previews proposals without updating the file. Rebuild after editing embedded data.

## Checks and limits

```sh
cargo test --release --locked citywide_coverage_and_clearance -- --nocapture
cargo test --release --locked surveyed_compounds_reach_the_street
cargo test --release --locked world::survey -- --nocapture
cargo test --release --locked walk_all_errands_and_pay_once_per_seat
```

The first check reports the three address counts. The settlement test samples each footprint, checks grade and road clearance and walks from the carriageway to each door. The survey tests probe walks, rendered geometry and repeated plans. A clear collision path does not prove the rendered doorway is clear. Repeated plans, simplified far views and decorative geometry without individual collision remain. Neither the counts nor the silhouette tests establish visual quality; [INTERIORS.md](INTERIORS.md) is a design brief, not a list of passed checks.
