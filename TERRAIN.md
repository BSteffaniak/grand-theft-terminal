# Port Meridian terrain and Lantern Drive

Coordinates are metres, Y up. The surveys in `data/terrain-*.in` are Rust array expressions compiled into the binary. There is no random terrain pass or startup file dependency. Edit a row, rebuild and run `cargo test --offline world -- --nocapture` and `cargo test --offline journey`.

The six alignments in `terrain-routes.in` total about 11.24 km. Lantern Drive is gold on the map; Garden Crescent, Saltmarsh Road, Fern Parkway, Circuit Ring and Breakwater Way are mint. `terrain-parks.in` retires interior grid streets and lots in twelve open areas. The park index checks nearby chords beyond the ordinary 40 m search radius. Use a fresh world for comparisons: saves in former buildings may no longer have a floor beneath them.

## Driving Lantern Drive

Start at **(-480, 80)** facing +Z on the Salt Exchange approach. Turn east with the road past (-386, 154), cross the Switchback meridian at (0, 240), and climb past (123, 356). The bend at (355, 446) doubles back through (284, 567). Follow the ridge east past (414, 648) and (614, 563), swing south at (814, 511), and return via (590, 277) to **(480, 160)**. Continue toward -Z on the existing street for High Lantern station. This is a continuous drivable route, not an AI itinerary.

`terrain-lantern.in` stores X, Z and the two tangent components per station. Adjacent Hermite spans share the same tangent. The runtime centreline is 64 chords per span, indexed in 16 m bins. The index keeps all candidates within 40 m: outside parks, a retained grid street is always within this radius. `road_distance` returns the minimum point-to-segment or street-axis distance, **not** an edge distance or a restriction on driving. Parcels within 30 m of the new centreline and street furniture within 10 m are omitted before both drawing and collision. Other parcel coordinates, seeds and room keys are unchanged. Existing saves located in removed buildings or on changed grades are not migrated by this module.

Measured with `world::terrain::tests::road_index_matches_unbinned_alignment`: 2,274.9 m horizontal length, sampled heights -0.32 to 16.99 m, peak absolute centre chord grade 5.30%. `validate` also checks 1 m longitudinal samples at offsets -5, -2, 0, 2 and 5 m at each chord start (6% limit), asphalt and obstacle clearance, and the retained street axes every 8 m (10% limit). These are sampled checks, not a continuous proof or a vehicle handling benchmark.

## Land and contact

`terrain-land.in` describes overlapping, tilted ellipses: centre X/Z, radii X/Z, eastward lean per metre of Z and signed relief. For normalized squared radius q the contribution is `relief * max(1-q,0)^3`. Signed lobes make the western basin, oblique ridge, saddle, drainage cuts and reservoir rim. Relief eases out at the railway apron (level through |Z| = 64 m) and the bridge bench. Lantern Drive adds a 6.5 cm crown with a smooth shoulder, suppressed at intersecting streets. Each occupied lot blends only its local foundation and doorstep back to the survey; the streets no longer interpolate between 80 m level pads. Short foundation surrounds can be steeper than the street grade limits.

- `height(x,z)` is bare ground, including road crown and foundation cuts. Use it for the ground mesh and ordinary foot contact.
- `drive_height(x,z,previous_y)` uses the previous support height, not camera height. At Z=120 the existing 5 m wide bridge climbs from X=±30 to a 5 m high span between X=±10. Under the span the midpoint between levels distinguishes the two supports. Ramps are filled; their short legacy footprint requires **27.8%** maximum grade, an exception to the street limits. The artist's bridge is separate geometry, not an extra 12 m wide ground road.
- `solid(Pos)` is a vehicle **point** test. Sample the body footprint and sweep/substep motion. It checks extent, open rail cuts, building envelopes, street furniture and the bridge sides/embankments. Doors do not admit cars. Pedestrian `walk` still resolves actual rooms, stairs, lifts and doors. Vehicle-to-vehicle and moving train contacts are separate.
- `surface(x,z)` returns dry grip multiplier and positive rolling deceleration (m/s²). Apply rain separately. Asphalt/bridge: (1.00, 0.14); sidewalk: (0.86, 0.25); gravel shoulders and industrial yards: (0.67, 0.64); grass: (0.51, 1.05). The material query does not imply an obstruction.

## Scope

This is an analytic heightfield plus one layered bridge, not a general triangle/support-ID system. It does not add water simulation, tunnels, split-level buildings, grade-separated road routing or new traffic paths. The old street network remains outside the parks alongside the authored curves. Decorative facade and roof details are not individually collidable. The bridge deck and rails follow the same sampled profile, including the eased ramp ends. The renderer's mesh resolution, traffic, minimap and rail geometry are separate concerns; tests here do not measure their visual agreement, suspension contact error or frame time.
