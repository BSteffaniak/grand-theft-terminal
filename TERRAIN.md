# Port Meridian terrain and regional roads

Coordinates are metres: +X east, +Z north, +Y up. The atlas is north up. The game compiles the survey into the binary; it does not read the authoring files at startup. The 80 m cells index objects, not streets. Roads follow finite segments between survey stakes. A shared junction permits a turn; a crossing on the overhead map may instead be a bridge or tunnel.

## Regional survey

The highways in `data/terrain-suburbs.in` meet local streets at fixed stakes. Sunhaven and Redstone use 12 m diagram units, with a few exact highway tie-ins. The ten town surveys in `data/geography/towns-0.in` through `towns-9.in` use metre offsets from the centres below, in registry order. District boundaries follow surveyed outlines rather than circles. Street frontage and slope affect how lots are divided; a level house pad can have a retaining face on the downhill side.

**Sunhaven (3200, −6500).** From the northern highway junction, Gilders Way runs south to Clockmarket. Dial Street leads to North Quay. From west to east the main crossings are Wren, Bellfounders and Golden Span. Bellfounders and Golden Span reach the two low islands; Lock Bridge links them east–west at Z −7040. Houseboat and Petrel continue south. Look for the quay at (2588, −6752), the garden at Wren Orchard (3944, −4904) and the Western Bluffs at (1616, −7916). The sea surface is Y 0, not the height of the channel bed.

**Redstone (−7200, 800).** The highway enters from the east. Take Eastbank Landing to Bullion Bridge and Bullion Exchange for the centre. Ember Rim Parkway follows the west rim south from Bullion to Foundry Bridge. Switchback Bridge crosses farther south at about Z −1120. The river is at Y 40; the three decks are at Y 110. Look for Miners Mutual (−7992, 1892) and the Tailings Track mine (−6996, 2132) northwest and north of the centre, or the freight yard at Dray Park (−6252, 20) on the east bank.

The atlas **Roads** selector targets the two city centres. For the towns, use the coordinates as map references. The last column describes landforms, not interaction prompts.

| Town | Centre X, Z | What to look for |
|---|---|---|
| Rookshale | −7300, 3650 | Log slide at the northern fork |
| Pennant Wick | 4300, 6000 | Deep basin west of town below the cliff road |
| Thimblecombe | −2350, 5450 | Stepped drying greens southwest of the centre on Needle Highway |
| Asterholt | 1700, 5150 | Seating banks north of town opening south to the gardens |
| Bellows End | −7120, −1950 | Three quarry benches to the southwest |
| Quince Lees | −4800, 5400 | Orchard banks to the north and northeast |
| Larkspindle | −220, 6750 | Millrace southeast of the centre between two bridges |
| Fallowglass | −5500, −3550 | Raised ballast between the loading roads |
| Plover Ness | 330, −7300 | Twin slip cuts southeast of town |
| Briar Post | 500, −4930 | Coach yards on either side of the highway and an oval paddock to the south |

## Offline map preview

From a source checkout with the default client feature, cached dependencies, system `base64`, Python 3 and Chrome or Chromium (`CHROME` overrides the executable):

```sh
out=target/geography/$(git rev-parse --short=7 HEAD)
GEOGRAPHY_DIR="$out" cargo test --release --locked --offline -j2 world::geography::export -- --exact --ignored --nocapture
python3 scripts/geography.py "$out"
```

Check that **one test passed** and `atlas.json` was written. Open `index.html` in that directory, select a sheet, drag to pan, scroll to zoom and hover for labels. Compare the roads, elevation, footprints and full PNGs between revision directories. Each settlement sheet covers 5 km square; Region, Port Meridian and Mill Creek provide context. Turn on issue markers, door walks or roof jumps separately. A marker is a probe hit, not necessarily a defect; a missing sample is not proof of isolation. See `scripts/geography.md` in the checkout for the layer definitions.

## Roadside cliff stops

| Route | Address | X, Z | Front room (E) |
|---|---|---|---|
| Cloud Road | Cloudline Inn | −4487, 3371 | Hot meal |
| High Divide | Divide Observatory | 2301, 3325 | Local forecast |
| Lighthouse Pass | Cape Signal House | −3852, −3102 | Local forecast |
| South Divide | Gorge Rescue Lodge | −44, −3510 | Treatment |

The doors face the road about 34 m from the building centre. The ravine starts behind the building. Run `cargo test --release cliff -- --nocapture` for the approach, drop and service checks.

## Driving Lantern Drive

Start at **(-480, 80)** facing +Z on the Salt Exchange approach. Turn east with the road past (-386, 154), cross the Switchback meridian at (0, 240), and climb past (123, 356). The bend at (355, 446) doubles back through (284, 567). Follow the ridge east past (414, 648) and (614, 563), swing south at (814, 511), and return via (590, 277) to **(480, 160)**. Continue toward -Z on the existing street for High Lantern station. This is a continuous drivable route, not an AI itinerary.

`terrain-lantern.in` stores X, Z and two tangent components per station. Other regional roads use surveyed junctions and length-limited tangents. Run `cargo test --release world::terrain -- --nocapture` for route continuity, grades and elevations.

- `drive_height(x,z,previous_y)` uses the previous support height, not camera height. At Z=120 the existing 5 m wide bridge climbs from X=±30 to a 5 m high span between X=±10. Under the span the midpoint between levels distinguishes the two supports. Ramps are filled; their short legacy footprint requires **27.8%** maximum grade, an exception to the street limits. The artist's bridge is separate geometry, not an extra 12 m wide ground road.
- `solid(Pos)` is a vehicle **point** test. Sample the body footprint and sweep/substep motion. It checks extent, open rail cuts, building envelopes, street furniture and the bridge sides/embankments. Doors do not admit cars. Pedestrian `walk` still resolves actual rooms, stairs, lifts and doors. Vehicle-to-vehicle and moving train contacts are separate.
- `surface(x,z)` returns dry grip multiplier and positive rolling deceleration (m/s²). Apply rain separately. Asphalt/bridge: (1.00, 0.14); sidewalk: (0.86, 0.25); gravel shoulders and industrial yards: (0.67, 0.64); grass: (0.51, 1.05). The material query does not imply an obstruction.

## Scope

The heightfield uses separate support layers for bridges and the Stonecut and Needle Highway tunnels. On Needle Highway north of Thimblecombe, the bore runs from about (−2645, 7649) to (−2594, 7816) beneath the ridge. At (4708, 414), the summit road crosses above the tunnel, which has 5.0 m of measured headroom. `water_level` identifies regional water surfaces independently of tyre support. The survey does not model general hydrology or arbitrary stacked roads. Decorative facade and roof details are not individually collidable. The bridge deck and rails follow the same sampled profile, including the eased ramp ends. The renderer's mesh resolution, traffic, minimap and rail geometry are separate concerns; tests here do not measure their visual agreement, suspension contact error or frame time.
