# Geography survey

From the repository root with the default client feature, system `base64`, Python 3 and local Chrome/Chromium (set `CHROME` to override its path):

```sh
out=target/geography/$(git rev-parse --short=7 HEAD)
GEOGRAPHY_DIR="$out" cargo test --release --locked --offline -j2 world::geography::export -- --exact --ignored --nocapture
python3 scripts/geography.py "$out"
```

Check that **one** test passed. The test requires `#[cfg(all(test, feature = "client"))] mod geography;` in `src/world.rs`. It writes `atlas.json` (default directory `target/geography`); the second command packages a standalone `index.html` and renders `<sheet>-{roads,elevation,footprints,full}.png` from the same canvas. Neither step needs network access. Keep old surveys in separate directories. Open the HTML directly, choose a sheet, drag/scroll and hover. Presets reset layer switches. Categorical overlays can be combined; hover to read the names. Issue markers, door walks and roof jumps are opt-in so dense samples do not cover the overhead map.

## Reading the data

- X east (right), Z north (up), Y elevation, metres. Each registry settlement has a 5,000 m square sheet. Region, Port Meridian and Mill Creek give additional context. `grids[].data` is base64, rows stored **south to north (increasing Z)**, displayed north up, X fastest, cell centres, `n × n` cells of `span/n` metres. Each five-byte cell is a little-endian signed ground height in decimetres, flags, district index and neighborhood/zoning index. The last two reference `districts` and `zones`. Flags: 1 ground lane, 2 water, 4 upper support, 8 lower support, 128 off sheet. Relief, contour intervals and tint range are local to each sheet.
- Elevation includes foundation grading. Regional water uses `water_level`, including the Redstone river and Sunhaven coast. Tick-zero creek and alpine water blocks are clipped against terrain. The road survey samples named bridges at upper tyre support and keeps crossing streets at grade. Support flags compare upper/lower tyre probes and rail deck against ground (0.1 m tolerance). They are not a complete vertical section. Small features can fall between cells. Named road vectors retain all stakes, including the separate layered network; intersections in projection do not imply turns.
- `buildings`: `[x,z,baseY,roofHeightAboveBase,yawRadians,halfWidth,halfDepth,groundPurpose,maxFoundationDelta]`. These are rotated ground footprints and roof decks, not facade ornament. Delta is the largest absolute base-to-finished-ground difference at centre, corners and edge midpoints. Values over 0.1 m are marked for review, not necessarily defects.
- `lines` groups `[label,[[x,y,z],…]]`; `points` groups `[label,x,y,z]`. Ground roads use the `verify_drive` chord, surface, clearance and longitudinal grade probes (6% Lantern Drive, 8% elsewhere). Layered roads check grade between stakes and follow support in both directions. Issue counts are probe hits, not distinct engineering defects.
- Traffic and bus markers are initial positions, not volume estimates. Train traces sample one leg per vehicle and ferries three legs, every 15 ticks. Footways and platform aprons are authored paths; door and stop walks come from the exit routers. Missing exits mean no returned route, not proven isolation. Roof links are directed motion traces: up to three launch offsets per side, nearby candidate roofs, held jump, first successful settled landing per side, 150 ticks maximum. This is a sample, not a reachability proof. No missing paths are filled in with straight lines.
