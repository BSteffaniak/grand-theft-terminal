# Port Meridian terrain and Lantern Drive

Coordinates are metres, Y up. The surveys in `data/terrain-*.in` are Rust array expressions compiled into the binary. There is no random terrain pass or startup file dependency. Edit a row, rebuild and run `cargo test --offline world -- --nocapture` and `cargo test --offline journey`.

`terrain-town.in`, `terrain-suburbs.in`, `terrain-routes.in`, `terrain-country.in` and Lantern Drive form one connected network of 112 routes (154.6 km). The 80 m cells index nearby objects; they do not generate roads. The road index measures distance to finite segments, not imaginary extensions. `terrain-mountains.in` and `terrain-scarps.in` describe the high country. The 40 m terrain survey spans −92.3 to 800.9 m, with a maximum rise of 107.1 m over 40 m. The road survey samples centreline elevations from −5.1 to 143.1 m and a maximum grade of 6.963%. Except for fixed historical addresses, buildings turn toward the road and blend into level foundations.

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

The analytic heightfield uses separate support layers for bridges and the Stonecut tunnel, not a general triangle/support-ID system. At (4708, 414), the summit road crosses above the tunnel, which has 5.0 m of measured headroom. It does not add water simulation, split-level buildings, general grade-separated road routing or fully simulated hydrology. Decorative facade and roof details are not individually collidable. The bridge deck and rails follow the same sampled profile, including the eased ramp ends. The renderer's mesh resolution, traffic, minimap and rail geometry are separate concerns; tests here do not measure their visual agreement, suspension contact error or frame time.
