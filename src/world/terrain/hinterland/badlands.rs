//! Southwest, west to east: dune sea, twin playas, split gorge and cut stone.
use super::smooth;

fn blend(from: f32, to: f32, weight: f32) -> f32 {
    from + (to - from) * weight
}

fn dunes(x: f32, z: f32, base: f32) -> f32 {
    let along = z + 6200.;
    let across = x + 8300. + 0.28 * along;
    let sand = smooth((-6600. - x + 180. * (along / 350.).sin()) / 900.);
    // Bow the crests along the wind front. Each long windward slope
    // returns to the trough over a much shorter slip face.
    let drift = across + 74. * (along / 180.).sin() + 32. * (across / 290.).sin();
    let phase = (drift / 260. + 0.74).rem_euclid(1.);
    let crest = smooth(phase / 0.74) * smooth((1. - phase) / 0.26);
    let amplitude = 34. + 11. * (along / 310. - across / 530.).sin();
    base + sand * (amplitude * crest - 5.)
}

fn playa_radius(x: f32, z: f32) -> f32 {
    let u = x + 5800.;
    let v = z + 6000.;
    let main = ((u + 0.24 * v) / 1120.).hypot(v / 940.);
    let south = ((u - 230.) / 720.).hypot((v + 1100.) / 800.);
    main.min(south) + 0.045 * (u / 125.).sin() * (v / 160.).sin()
}

fn canyon(x: f32, z: f32, base: f32) -> f32 {
    let v = z + 6200.;
    let axis = -3500. + 280. * (v / 460.).sin() + 92. * (v / 130.).sin();
    let offset = x - axis;
    // The western tributary shares the main bed at the confluence. Take
    // the deeper cut rather than excavating twice where the channels meet.
    let fork = offset + 0.48 * v.max(0.);
    let distance = offset.abs().min(1.6 * fork.abs());
    let mesa = smooth((1450. - (x + 3500.).abs()) / 600.);
    let rim = base + 78. + 14. * (v / 300.).sin();
    let bed = 18. + 0.003 * v;
    let wall = 0.31 * smooth((distance - 55.) / 95.)
        + 0.52 * smooth((distance - 180.) / 110.)
        + 0.17 * smooth((distance - 290.) / 200.);
    blend(base, blend(bed, rim, wall), mesa)
}

fn quarry_radius(x: f32, z: f32) -> f32 {
    // Squared-off corners and a skewed long axis distinguish the workings
    // from the rounded playa margins.
    let u = x + 1350.;
    let v = z + 5550.;
    let north = ((u - 0.18 * v) / 760.).abs().max((v / 680.).abs());
    let south = ((u + 240. + 0.25 * v) / 570.)
        .abs()
        .max(((v + 1530.) / 610.).abs());
    north.min(south)
}

fn quarry(r: f32, base: f32) -> f32 {
    // Fixed elevations keep the benches level even over rolling ground.
    let mut level = 14.;
    for toe in [0.23, 0.41, 0.59, 0.77] {
        level += 15. * smooth((r - toe) / 0.07);
    }
    blend(level, base, smooth((r - 0.94) / 0.32))
}

pub(super) fn height(x: f32, z: f32, base: f32) -> f32 {
    let edge = (x + 10000.).min(-x).min(z + 8200.).min(-4300. - z);
    if edge <= 0. {
        return base;
    }

    let mut h = base;
    if x < -6400. {
        h = dunes(x, z, h);
    }
    if (-7400. ..-4200.).contains(&x) {
        let r = playa_radius(x, z);
        let salt = smooth((1.12 - r) / 0.4);
        h = blend(h, 32., salt);
    }
    if (-4950. ..-2050.).contains(&x) {
        h = canyon(x, z, h);
    }
    if x > -2500. {
        h = quarry(quarry_radius(x, z), h);
    }
    blend(base, h, smooth(edge / 380.))
}

#[cfg(test)]
mod tests {
    use super::height;

    #[test]
    fn regional_edges_return_to_the_supplied_base() {
        for (x, z, dx, dz) in [
            (-10000., -6200., 1., 0.),
            (0., -5500., -1., 0.),
            (-3500., -8200., 0., 1.),
            (-3500., -4300., 0., -1.),
        ] {
            assert_eq!(height(x, z, 63.), 63.);
            assert_eq!(height(x - dx, z - dz, 63.), 63.);
            assert!((height(x + dx, z + dz, 63.) - 63.).abs() < 0.01);
        }
    }

    #[test]
    fn dune_slip_face_drops_to_the_eastern_trough() {
        let crest = height(-8300., -6200., 50.);
        assert!(crest - height(-8240., -6200., 50.) > 30.);
        assert!(crest - height(-8360., -6200., 50.) < 12.);
    }

    #[test]
    fn both_playas_replace_the_rolling_base() {
        assert_eq!(height(-5800., -6000., 44.), 32.);
        assert_eq!(height(-5570., -7100., 67.), 32.);
    }

    #[test]
    fn gorge_has_a_bed_shelf_and_high_rim() {
        assert_eq!(height(-3500., -6200., 50.), 18.);
        let shelf = height(-3340., -6200., 50.);
        assert!((50. ..55.).contains(&shelf));
        assert_eq!(height(-2900., -6200., 50.), 128.);
    }

    #[test]
    fn quarry_benches_are_level_between_risers() {
        assert_eq!(height(-1350., -5550., 50.), 14.);
        assert_eq!(height(-1100., -5550., 47.), 29.);
        assert_eq!(height(-1050., -5550., 62.), 29.);
        assert_eq!(height(-950., -5550., 50.), 44.);
    }
}
