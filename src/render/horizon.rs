//! Survey-backed terrain beyond the detailed street tiles. Square rings share
//! vertices across changes in resolution, including the exact paving perimeter.
use super::{
    Environment, FrameBuffer, Mesh, Pos, Vec3, View, marks, mix, point, rgb, smooth, world,
};
use crate::stage::{Ground, Stage};

use std::{cell::RefCell, rc::Rc};

mod survey;
use super::service::far::Origin;
use survey::Survey;

pub(super) const FAR: f64 = 8500.;

// Mean density along a sight line through the marine layer. Above sea level
// the profile is 1/(1 + y/H)^2; its integral reduces to this endpoint product.
// Leave a high-altitude floor for distant mountain ranges.
pub(super) fn marine_density(eye: f32, target: f32) -> f32 {
    let scale = |y: f32| 1. + y.max(0.) / 120.;
    0.24 + 0.76 / (scale(eye) * scale(target))
}

#[test]
fn marine_layer_thins_above_the_quay_in_either_direction() {
    assert_eq!(marine_density(0., 0.), 1.);
    let climb = marine_density(0., 360.);
    assert_eq!(climb, marine_density(360., 0.));
    assert!(climb < 0.5 && climb > marine_density(360., 360.));
}

// Sea datum is shared with the marine simulation. Keep the historical
// channel and inland cuts below zero; they have their own surveyed surfaces.
pub(super) fn surface(x: f32, z: f32, y: f32) -> f32 {
    if x >= 5140. || z <= -8240. {
        y.max(0.)
    } else {
        y
    }
}

/// Broad changes in vegetation and exposed stone, not per-triangle speckle.
pub(super) fn material(x: f32, z: f32, y: f32, slope: f32) -> u32 {
    let coast = x >= 5140. || z <= -8240.;
    if coast && y <= 0.15 {
        return if world::ocean(x, z) {
            mix(
                0x0e405e,
                0x14627c,
                0.5 + 0.5 * (x * 0.013 + z * 0.026).sin(),
            )
        } else {
            0x259d9e
        };
    }
    // The detailed mesh ends at a tile boundary, not at the city limit.
    // Keep surveyed rural shoulders and hillside roads on the first rings.
    let d = world::road_distance(x, z);
    if (d <= 12. || world::downtown(x, z))
        && let Some(finish) = world::finish(x, z, d)
    {
        return finish.color(x, z);
    }
    let moisture =
        0.5 + 0.26 * (x * 0.021 + z * 0.009).sin() + 0.20 * (z * 0.033 - x * 0.007).cos();
    let meadow = mix(0xc0b866, 0x41794c, moisture);
    let forest = mix(meadow, 0x163f3b, smooth((y + moisture * 55. - 30.) / 110.));
    let alpine = mix(forest, 0x888563, smooth((y - 180.) / 160.));
    let stone = mix(0x3b425a, 0x927865, moisture);
    let rock = mix(
        alpine,
        stone,
        smooth((slope - 0.24) / 0.46).max(smooth((y - 310.) / 150.)),
    );
    if coast {
        let beach = mix(0x9d785c, 0xf6d491, smooth(y / 2.5));
        return mix(
            beach,
            rock,
            smooth((y - 4.) / 9.).max(smooth((slope - 0.12) / 0.32)),
        );
    }
    // Southwest dunes, salt pans and red sandstone benches. Use broad bands
    // tied to elevation so distant facets don't shimmer at half-cell density.
    let dry = smooth((-z - 4250.) / 500.) * smooth(-x / 750.);
    if dry > 0. {
        let strata = 0.5 + 0.5 * (y * 0.28 + x * 0.003).sin();
        let sandstone = mix(0x974332, 0xe69759, strata);
        let dune = mix(0xb67a48, 0xf5d392, moisture);
        let salt =
            smooth((x + 7400.) / 500.) * smooth((-x - 4200.) / 500.) * smooth((42. - y) / 9.);
        let desert = mix(
            mix(sandstone, dune, smooth((-x - 4650.) / 950.)),
            0xf6e9cf,
            salt,
        );
        return mix(rock, desert, dry);
    }
    // Accumulation extends down sheltered gullies but leaves steep ribs bare.
    let snow = smooth((y - 405. + moisture * 105. - slope * 135.) / 68.)
        * (1. - smooth((slope - 0.73) / 0.46));
    let ice = mix(0xa6c7ec, 0xfffdf6, smooth((y - 370.) / 155.));
    mix(rock, ice, snow)
}

#[cfg(test)]
thread_local! {
    static STREAM_COUNTS: std::cell::Cell<[u64; 4]> = const { std::cell::Cell::new([0; 4]) };
    pub(super) static SURVEY_TIME: std::cell::Cell<std::time::Duration> = const {std::cell::Cell::new(std::time::Duration::ZERO)};
}

/// Drain this presenter's horizon sides: accepted jobs, ready results consumed,
/// synchronous builds, and the subset of builds with a worker holding the ticket.
#[cfg(test)]
pub(in crate::render) fn take_stream_counts() -> [u64; 4] {
    STREAM_COUNTS.take()
}

#[derive(Default, Clone)]
pub(super) struct Horizon {
    current: Option<Rc<Survey>>,
    // Preview rollback restores current and ahead, but keep the exact geometry
    // it demanded. Three distinct centers cover a corner and its return trip.
    recent: Rc<RefCell<[Option<Rc<Survey>>; 3]>>,
    ahead: [Option<Rc<Survey>>; 2],
}

impl Horizon {
    fn lookup(&self, center: (i32, i32)) -> Option<Rc<Survey>> {
        self.current
            .iter()
            .chain(self.recent.borrow().iter().flatten())
            .chain(self.ahead.iter().flatten())
            .find(|s| s.center == center)
            .cloned()
    }

    fn survey<'a>(
        &self,
        center: (i32, i32),
        mut others: impl Iterator<Item = &'a Self>,
    ) -> Rc<Survey> {
        self.lookup(center)
            .or_else(|| others.find_map(|h| h.lookup(center)))
            .unwrap_or_else(|| Rc::new(Survey::new(center)))
    }

    pub(super) fn select<'a>(
        &mut self,
        center: (i32, i32),
        others: impl Iterator<Item = &'a Self>,
    ) {
        if self.current.as_ref().is_none_or(|s| s.center != center) {
            let survey = self.survey(center, others);
            let mut recent = self.recent.borrow_mut();
            let index = recent
                .iter()
                .position(|slot| slot.as_ref().is_some_and(|s| s.center == center))
                .unwrap_or(recent.len() - 1);
            recent[..=index].rotate_right(1);
            recent[0] = Some(survey.clone());
            self.current = Some(survey);
        }
    }

    pub(super) fn predict<'a>(
        &mut self,
        centers: [Option<(i32, i32)>; 2],
        others: impl Iterator<Item = &'a Self> + Clone,
    ) {
        // Look up both before replacing either: the corner can become the first
        // crossing, even if the presenter skipped the intervening tile.
        self.ahead = centers.map(|key| key.map(|c| self.survey(c, others.clone())));
        // At most one survey's worth of submissions per approach frame.
        for survey in self.ahead.iter().flatten() {
            if survey.schedule(Origin::Predicted) {
                break;
            }
        }
    }

    pub(super) fn start_current(&self) {
        self.current.as_ref().unwrap().schedule(Origin::Current);
    }

    // Retry any submissions that could not fit before scene assembly.
    pub(super) fn alongside_ground(&self, ground: impl FnOnce()) {
        self.start_current();
        ground();
    }

    pub(super) fn draw(
        &self,
        raster: &mut Stage,
        frame: &mut FrameBuffer,
        view: &View,
        env: &Environment,
    ) {
        let survey = self.current.as_ref().unwrap();
        for side in 0..4 {
            if !survey.ready(side) {
                let (min, max) = side_bounds(survey.center, side);
                if !view.box_visible(min, max) {
                    continue;
                }
            }
            let mesh = survey.side(side);
            if let Some((a, b)) = mesh.bounds()
                && view.box_visible(a, b)
            {
                let ground = if raster.renderer.is_library() {
                    Ground::Part(survey.part(side))
                } else {
                    Ground::Mesh(mesh)
                };
                raster.draw_ground(frame, view, env, ground);
            }
        }
    }
}

const INNER: i32 = 180;
const MAX_STEP: i32 = 480;

// The last ring can overshoot FAR by one step. Its corners span the
// transverse axis (including the surveyed inner marks and road strip).
// Keep the entire finite height domain: pitched views may need the exact
// mesh, but no terrain or foundation height estimate can hide a side.
fn side_bounds((tx, tz): (i32, i32), side: usize) -> (Vec3, Vec3) {
    let x = (tx * 40 + 20) as f32;
    let z = (tz * 40 + 20) as f32;
    let near = INNER as f32;
    let far = (FAR as i32 + MAX_STEP) as f32;
    let (left, right, south, north) = match side {
        0 => (x - far, x + far, z + near, z + far),
        1 => (x + near, x + far, z - far, z + far),
        2 => (x - far, x + far, z - far, z - near),
        _ => (x - far, x - near, z - far, z + far),
    };
    // point reflects Z, so north is the minimum raster Z.
    (
        point(Pos::new(left, f32::MIN, north)),
        point(Pos::new(right, f32::MAX, south)),
    )
}

fn side_mesh(tx: i32, tz: i32, side: usize) -> Mesh {
    mesh_with_strip(tx, tz, side, 72)
}

fn mesh_with_strip(tx: i32, tz: i32, side: usize, strip: i32) -> Mesh {
    let mut mesh = Mesh::new();
    let cx = (tx * 40 + 20) as f32;
    let cz = (tz * 40 + 20) as f32;
    let white = rgb(0xffffff).rgb().unwrap();
    let mut inner: Vec<(f32, u32)> = Vec::new();
    let mut outer = Vec::new();
    let mut radius = INNER;
    loop {
        // Each edge runs clockwise in X/Z; its endpoints are the exact corners
        // used by the two adjacent sides.
        let mut sample = |u: f32, surveyed: Option<f32>| {
            let r = radius as f32;
            let (x, z) = match side {
                0 => (cx + u, cz + r),
                1 => (cx + r, cz - u),
                2 => (cx - u, cz - r),
                _ => (cx - r, cz + u),
            };
            // Preserve the original f32 coordinate: subtracting the ring
            // origin and adding it back can move a lane edge by a few ulps.
            let (x, z) = match surveyed {
                Some(v) if side.is_multiple_of(2) => (v, z),
                Some(v) => (x, v),
                None => (x, z),
            };
            let y = surface(x, z, world::height(x, z));
            let id = mesh.push_vertex(point(Pos::new(x, y, z)), white);
            outer.push((u / r, id));
        };
        if radius == INNER {
            let axis = if side.is_multiple_of(2) { tx } else { tz };
            let origin = (axis * 40 + 20) as f32;
            let reverse = side == 1 || side == 2;
            for i in -4..=4 {
                let mut coords = marks(axis + if reverse { -i } else { i });
                if reverse {
                    coords.reverse();
                }
                for &v in coords.iter().skip(usize::from(i != -4)) {
                    sample(if reverse { origin - v } else { v - origin }, Some(v));
                }
            }
        } else {
            // Keep the first bands finer than a carriageway, then taper.
            // The merge below supports unequal counts without split seams.
            let half = match radius {
                ..=300 => 48,
                301..=500 => 32,
                _ => 18,
            };
            // Keep a world-aligned strip straight ahead through the kilometre
            // handoff. Otherwise the widening angular grid strides across an
            // entire carriageway between rings, even on a straight retreat.
            // Replace (don't overlay) coarse samples inside the strip; retain
            // both corners and let the same zipper join the two resolutions.
            // Once angular spacing exceeds 8 m, carry the neighbouring
            // tile on either side too. Leave the finer inner rings alone.
            let width = match radius {
                ..=300 => 32,
                301..=1120 => strip,
                _ => 0,
            };
            let inner_steps = width * half / radius;
            for i in -half..-inner_steps {
                sample(radius as f32 * i as f32 / half as f32, None);
            }
            if width > 0 {
                for u in (-width..-32).step_by(8) {
                    sample(u as f32, None);
                }
                for i in -8..=8 {
                    sample(4. * i as f32, None);
                }
                for u in (40..=width).step_by(8) {
                    sample(u as f32, None);
                }
            } else {
                sample(0., None);
            }
            for i in inner_steps + 1..=half {
                sample(radius as f32 * i as f32 / half as f32, None);
            }
            // Merge sorted edge parameters. No T-junctions at the transition
            // from the fine boundary to the first coarse band.
            let (mut a, mut b) = (0, 0);
            while a + 1 < inner.len() || b + 1 < outer.len() {
                let i = inner[a].1;
                let j = outer[b].1;
                let ids = if b + 1 == outer.len()
                    || (a + 1 < inner.len() && inner[a + 1].0 <= outer[b + 1].0)
                {
                    a += 1;
                    [i, inner[a].1, j]
                } else {
                    b += 1;
                    [i, outer[b].1, j]
                };
                let [p, q, r] = ids.map(|k| mesh.vertices()[k as usize].position);
                let n = (q - p).cross(r - p);
                let slope = n.x.hypot(n.z) / n.y.abs().max(1e-6);
                let m = (p + q + r).scale(1. / 3.);
                let color = material(m.x as f32, -m.z as f32, m.y as f32, slope as f32);
                mesh.push_triangle(ids, rgb(color).rgb());
            }
        }
        if radius >= FAR as i32 {
            break;
        }
        std::mem::swap(&mut inner, &mut outer);
        outer.clear();
        radius += (radius / 11).clamp(12, MAX_STEP);
    }
    mesh
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cold_draw_skips_rear_side_until_turn_and_matches_warm_draw() {
        use bmux_tui::geometry::Rect;
        use bmux_tui_components::world::Camera;

        let mut horizon = Horizon::default();
        horizon.select((0, 0), std::iter::empty());
        let survey = horizon.current.as_ref().unwrap();
        let draw = |direction| {
            let eye = point(Pos::new(20., 12., 20.));
            let camera = Camera::new(eye, eye.add_scaled(Vec3::Z, direction)).clip(0.08, FAR);
            let view = View::new(&camera, Rect::new(0, 0, 80, 24).size(), 2.).unwrap();
            let mut raster = Stage::default();
            let mut frame = FrameBuffer::new();
            let env = Environment::default();
            raster.begin(&mut frame, &view, &env);
            horizon.draw(&mut raster, &mut frame, &view, &env);
            frame
        };
        let north = draw(-1.);
        assert!(survey.ready(0));
        assert!(!survey.ready(2));
        let south = draw(1.);
        assert!(survey.ready(2));
        assert_eq!(north, draw(-1.));
        assert_eq!(south, draw(1.));
    }

    #[test]
    fn corner_promotion_preserves_previous_survey_and_releases_wrong_turn() {
        let mut h = Horizon::default();
        h.select((-1, 0), std::iter::empty());
        let start = h.current.clone().unwrap();
        let mesh = start.side(0);
        h.predict([Some((0, 0)), Some((0, -1))], std::iter::empty());
        let skipped = Rc::downgrade(h.ahead[0].as_ref().unwrap());
        let corner = h.ahead[1].clone().unwrap();
        h.select((0, -1), std::iter::empty());
        assert!(Rc::ptr_eq(&corner, h.current.as_ref().unwrap()));
        h.predict([Some((1, -1)), None], std::iter::empty());
        assert!(skipped.upgrade().is_none());
        h.select((-1, 0), std::iter::empty());
        assert!(std::ptr::eq(mesh, h.current.as_ref().unwrap().side(0)));
        h.predict([None; 2], std::iter::empty());
        assert!(h.lookup((1, -1)).is_none());
    }

    #[test]
    fn reversing_through_a_corner_reuses_exact_sides_and_evicts_the_oldest() {
        let mut h = Horizon::default();
        let [a, b, c] = [(-2, 7), (-1, 7), (-1, 8)];
        take_stream_counts();
        for center in [a, b, c] {
            h.select(center, std::iter::empty());
            h.current.as_ref().unwrap().side(0);
        }
        assert_eq!(take_stream_counts(), [0, 0, 3, 0]);
        let oldest = Rc::downgrade(h.current.as_ref().unwrap());
        for center in [b, a] {
            h.select(center, std::iter::empty());
            let mesh = h.current.as_ref().unwrap().side(0);
            assert!(*mesh == side_mesh(center.0, center.1, 0));
        }
        assert_eq!(take_stream_counts(), [0; 4]);
        h.select((128, -4), std::iter::empty());
        assert!(oldest.upgrade().is_none());
        assert!(h.lookup(a).is_some() && h.lookup(b).is_some());
    }

    #[test]
    fn preview_of_new_city_keeps_geometry_not_selection_or_predictions() {
        let mut h = Horizon::default();
        h.select((0, 0), std::iter::empty());
        let city = (128, -4);
        let mut preview = h.clone();
        preview.select(city, std::iter::empty());
        let survey = preview.current.as_ref().unwrap();
        let exact = Rc::downgrade(survey);
        survey.side(2);
        drop(preview);

        assert_eq!(h.current.as_ref().unwrap().center, (0, 0));
        assert!(h.ahead.iter().all(Option::is_none));
        take_stream_counts();
        h.select(city, std::iter::empty());
        let survey = h.current.as_ref().unwrap();
        assert!(Rc::ptr_eq(survey, &exact.upgrade().unwrap()));
        assert!(*survey.side(2) == side_mesh(city.0, city.1, 2));
        assert_eq!(take_stream_counts(), [0; 4]);
        // An unseen side must still build at the new center.
        assert!(*survey.side(0) == side_mesh(city.0, city.1, 0));
        assert_eq!(take_stream_counts(), [0, 0, 1, 0]);
    }

    #[test]
    fn shared_prediction_and_unpredicted_crossing_match_serial() {
        let mut a = Horizon::default();
        let mut b = Horizon::default();
        a.select((128, -4), std::iter::empty());
        a.predict([Some((129, -4)), None], std::iter::empty());
        b.select((129, -4), std::iter::once(&a));
        assert!(Rc::ptr_eq(
            a.ahead[0].as_ref().unwrap(),
            b.current.as_ref().unwrap()
        ));
        for center in [(129, -4), (-5, 7), (129, -4)] {
            a.select(center, std::iter::empty());
            a.alongside_ground(|| {});
            let survey = a.current.as_ref().unwrap();
            for side in 0..4 {
                let mesh = survey.side(side);
                assert!(*mesh == side_mesh(center.0, center.1, side));
                let (lo, hi) = side_bounds(center, side);
                let (a, b) = mesh.bounds().unwrap();
                assert!(lo.x <= a.x && lo.y <= a.y && lo.z <= a.z);
                assert!(hi.x >= b.x && hi.y >= b.y && hi.z >= b.z);
            }
        }
        assert!(Rc::ptr_eq(
            a.current.as_ref().unwrap(),
            b.current.as_ref().unwrap()
        ));
    }

    #[test]
    fn horizon_joins_detailed_tiles_and_neighbouring_sides() {
        let north = side_mesh(0, 0, 0);
        let east = side_mesh(0, 0, 1);
        let edge = |mesh: &Mesh| {
            mesh.vertices()
                .iter()
                .map(|v| v.position)
                .filter(|p| p.x == -p.z)
                .collect::<Vec<_>>()
        };
        assert_eq!(edge(&north), edge(&east));
        assert!(edge(&north).len() > 30);
        let tile = super::super::ground(0, 4);
        for v in tile.vertices().iter().take(marks(0).len() * marks(4).len()) {
            if v.position.z == -200. {
                assert!(north.vertices().iter().any(|w| w.position == v.position));
            }
        }
        for tri in north.triangles() {
            let [a, b, c] = tri.indices.map(|i| north.vertices()[i as usize].position);
            assert!((b - a).cross(c - a).y > 0.);
        }
    }

    // Resolve a fixed road witness in the triangles actually submitted, not
    // by querying material() at the witness (which misses coarse aliasing).
    fn asphalt_at(mesh: &Mesh, x: f64, z: f64) -> Option<bool> {
        use bmux_tui_components::world::Vec3;
        for tri in mesh.triangles() {
            let [a, b, c] = tri.indices.map(|i| mesh.vertices()[i as usize].position);
            let edge = |p: Vec3, q: Vec3| (q.x - p.x) * (-z - p.z) - (q.z - p.z) * (x - p.x);
            let det = (b.x - a.x) * (c.z - a.z) - (b.z - a.z) * (c.x - a.x);
            if det.abs() > 1e-9
                && [edge(a, b), edge(b, c), edge(c, a)]
                    .iter()
                    .all(|v| v * det.signum() >= -1e-8)
            {
                return Some(
                    [0x464e59, 0x373f48]
                        .iter()
                        .any(|&p| tri.color == rgb(p).rgb()),
                );
            }
        }
        None
    }

    #[test]
    fn offset_meridian_pavement_handoffs() {
        // Retreat south one tile west of the original sightline. Both
        // lanes lie outside the old ±32 m strip. Keep the verge unpaved.
        let probes = [-2.2, 2.2, 10.2];
        let near = super::super::ground(0, 1);
        assert_eq!(
            asphalt_at(&super::super::ground(-1, 1), -2.2, 40.7),
            Some(true)
        );
        assert_eq!(asphalt_at(&near, 2.2, 40.7), Some(true));
        assert_eq!(asphalt_at(&near, 10.2, 40.7), Some(false));
        let sweep = |build: fn(i32, i32, usize) -> Mesh| {
            let mut previous = [true; 2];
            let (mut losses, mut returns, mut holes, mut spill) = (0, 0, 0, 0);
            let mut triangles = 0;
            // The first four of 25 tile changes still draw detailed ground.
            for shift in 5..=25 {
                let mesh = build(-2, 1 - shift, 0);
                triangles = triangles.max(mesh.triangles().len());
                let hits = probes.map(|x| asphalt_at(&mesh, x, 40.7));
                holes += hits.iter().filter(|hit| hit.is_none()).count();
                spill += usize::from(hits[2] == Some(true));
                for (was, hit) in previous.iter_mut().zip(hits) {
                    let paved = hit == Some(true);
                    losses += usize::from(*was && !paved);
                    returns += usize::from(!*was && paved);
                    *was = paved;
                }
            }
            ((losses, returns, holes, spill), triangles)
        };
        let before = sweep(|x, z, side| mesh_with_strip(x, z, side, 32));
        let after = sweep(side_mesh);
        println!(
            "Meridian cx=-60, 21 horizon handoffs, 2 lanes + verge: \
             ((losses, returns, holes, spill), triangles) {before:?} -> {after:?}"
        );
        assert!(before.0.0 > 0, "old strip must reproduce pavement loss");
        assert_eq!(after.0, (0, 0, 0, 0));
        assert!(after.1 * 100 <= before.1 * 105);
    }

    #[test]
    #[ignore = "K05 serial sweep: 1 m geometry probes, every horizon re-centre"]
    fn kilometre_road_water_and_bridge_handoffs() {
        // Retreat due south of Meridian. The fixed lane sample changes mesh
        // only at a tile-centre handoff. Count losses AND returns separately.
        let near = super::super::ground(0, 1);
        let mut road = asphalt_at(&near, 2.2, 40.7).unwrap();
        assert!(road);
        let mut losses = 0;
        let mut returns = 0;
        let mut gaps = 0;
        let mut transitions = 0;
        let mut last = 1;
        for d in 0..=1000 {
            let tz = ((40.7 - f64::from(d)) / 40.).floor() as i32;
            if tz == last {
                continue;
            }
            last = tz;
            transitions += 1;
            let present = if tz >= -3 {
                asphalt_at(&near, 2.2, 40.7)
            } else {
                asphalt_at(&side_mesh(0, tz, 0), 2.2, 40.7)
            };
            if present != Some(road) {
                println!("Meridian 2.2,40.7 at {d}m: asphalt {road} -> {present:?}");
            }
            gaps += usize::from(present.is_none());
            let next = present.unwrap_or(false);
            losses += usize::from(road && !next);
            returns += usize::from(!road && next);
            road = next;
        }
        println!(
            "Meridian handoffs={transitions} pavement losses={losses} returns={returns} holes={gaps}"
        );
        assert_eq!(transitions, 25);
        assert_eq!(gaps, 0);
        assert_eq!((losses, returns), (0, 0), "Meridian pavement popped");

        // Independently retreat west from Harbor, keeping the same tide.
        // Require both the shaded channel under the span and open water
        // beyond its fascia, plus deck support. This is a submission probe,
        // not a claim that distant or occluded pixels remain identifiable.
        let mut g = crate::fresh(1);
        g.tick = 81_000;
        let mut blocks = Vec::new();
        let mut last_count = None;
        let mut switches = 0;
        let mut missing = [0usize; 3];
        for d in 0..=1000 {
            let eye = Pos::new(4880. - d as f32, 25., 240.);
            g.players[0].pos = eye;
            blocks.clear();
            world::blocks(&g, 0, &mut blocks);
            let mut found = [false; 3];
            let mut deck = 0;
            for b in &blocks {
                let covers = |x: f32| {
                    (b.pos.x - x).abs() <= b.size.x * 0.5
                        && (b.pos.z - 240.).abs() <= b.size.z * 0.5
                };
                match b.color {
                    0x194450 => found[0] |= covers(4880.),
                    0x287784 => found[1] |= covers(4866.),
                    0x67707a if (b.pos.x - 4880.).abs() < 0.1 => {
                        deck += 1;
                        found[2] |= covers(4880.) && (b.pos.y + b.size.y * 0.5 - 6.).abs() < 0.01;
                    }
                    _ => {}
                }
            }
            for (n, hit) in missing.iter_mut().zip(found) {
                *n += usize::from(!hit);
            }
            if last_count.is_some_and(|n| n != deck) {
                switches += 1;
                println!("Harbor at {d}m: deck parts {last_count:?} -> {deck}");
            }
            last_count = Some(deck);
        }
        println!(
            "Harbor: 1001 stations, detail switches={switches} missing shade/open/deck={missing:?}"
        );
        assert!(switches > 0);
        assert_eq!(missing, [0; 3]);
    }

    #[test]
    #[ignore = "release terrain-only timings"]
    fn horizon_cost() {
        use bmux_tui::geometry::Size;
        use bmux_tui_components::world::{Camera, Vec3};
        use std::time::Instant;
        let cells = Size::new(120, 40);
        let env = Environment::default();
        let mut raster = Stage::default();
        let mut frame = FrameBuffer::for_cells(cells);
        let mut horizon = Horizon::default();
        let mut warm = Vec::new();
        let mut cold = Vec::new();
        for i in 0..13 {
            let eye = point(Pos::new(i as f32 * 40., 35., 80.));
            let camera = Camera::new(eye, eye.add_scaled(Vec3::Z, -1.)).clip(0.08, FAR);
            let view = View::new(&camera, cells, 2.).unwrap();
            for j in 0..8 {
                raster.begin(&mut frame, &view, &env);
                let start = Instant::now();
                horizon.select((i, 2), std::iter::empty());
                horizon.alongside_ground(|| {});
                horizon.draw(&mut raster, &mut frame, &view, &env);
                let elapsed = start.elapsed().as_micros();
                std::hint::black_box(&frame);
                if j == 0 {
                    cold.push(elapsed);
                } else {
                    warm.push(elapsed);
                }
            }
        }
        cold.sort_unstable();
        warm.sort_unstable();
        println!(
            "120x40 horizon median: cached {} us, rebuild+draw {} us",
            warm[warm.len() / 2],
            cold[cold.len() / 2]
        );
    }
}

#[test]
fn sea_datum_preserves_inland_cuts_and_dry_islands() {
    assert_eq!(surface(6000., 0., -36.), 0.);
    assert_eq!(surface(0., -8600., -1.), 0.);
    assert_eq!(surface(4708., 390., -3.), -3.);
    assert_eq!(surface(6720., 4350., 86.), 86.);
}
