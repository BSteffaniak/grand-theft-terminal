//! Bed and postal survey in diagram coordinates (12 metres per pixel).
//! No calls into settlement, terrain or the road index: all three query us.

type Point = (f32, f32);

#[rustfmt::skip]
const COAST: &[Point] = &[
    (362.,-1000.),(362.,-54.),(321.,-20.),(294.,0.),(335.,58.),(329.,82.),(284.,96.),(242.,135.),
    (257.,169.),(327.,134.),(344.,164.),(312.,219.),(262.,244.),(239.,269.),
    (290.,320.),(282.,360.),(282.,500.),
];
#[rustfmt::skip]
const FAIRWAY: &[Point] = &[
    (-80.,204.),(0.,204.),(80.,201.),(125.,213.),(162.,209.),(200.,205.),
    (238.,196.),(275.,178.),(317.,165.),(356.,153.),
];
#[rustfmt::skip]
const MILLRACE: &[Point] = &[
    (144.,211.),(157.,239.),(188.,244.),(222.,231.),(248.,219.),(266.,182.),
];
const LOCK: &[Point] = &[(197., 205.), (201., 222.), (198., 241.)];

fn diagram(x: f32, z: f32) -> Point {
    (200. + (x - 3200.) / 12., 180. - (z + 6500.) / 12.)
}

// Signed distance to an open coast (land on the west), or unsigned
// distance to a canal axis. Parity matters at the folded northern spit.
fn distance((u, v): Point, line: &[Point], coast: bool) -> f32 {
    let mut sea = false;
    let mut best = f32::INFINITY;
    for pair in line.windows(2) {
        let (a, b) = pair[0];
        let (c, d) = pair[1];
        let (x, y) = (u - a, v - b);
        let (dx, dy) = (c - a, d - b);
        if coast && (b > v) != (d > v) && x > y * dx / dy {
            sea = !sea;
        }
        let t = ((x * dx + y * dy) / (dx * dx + dy * dy)).clamp(0., 1.);
        best = best.min((x - t * dx).powi(2) + (y - t * dy).powi(2));
    }
    if sea { -best.sqrt() } else { best.sqrt() }
}

fn shore(p: Point) -> f32 {
    let (u, v) = p;
    let mut bank = distance(p, COAST, true);
    // The signed coastal distance stays valid outside the drawing. The
    // mouths themselves have finite end caps, not infinite river lines.
    if (128. ..282.).contains(&v) {
        bank = bank.min(distance(p, FAIRWAY, false) - 6.);
        if (120. ..290.).contains(&u) {
            bank = bank
                .min(distance(p, MILLRACE, false) - 4.)
                .min(distance(p, LOCK, false) - 3.5);
        }
    }
    // The chart's two lifeboat stations have paired slips 12 m apart.
    // A narrow breakwater reaches the east launch; South Sound cuts back
    // into the beach. Both faces are flush with chart zero at the dock.
    let jetty = (4. - (v - 180.).abs())
        .min(u - 322.)
        .min(diagram(5241., -6500.).0 - u);
    let sound = (u - 200.).abs() - 9. - (v - 337.).clamp(0., 35.) * 1.6;
    bank.max(jetty).min(sound.max(diagram(3200., -8383.).1 - v))
}

// Compact hill with peak slope 1.54 * rise / smaller radius. Use the
// higher of adjoining spurs, not their sum, to keep traverses below 7%.
fn hill((u, v): Point, x: f32, y: f32, w: f32, h: f32, rise: f32) -> f32 {
    rise * (1. - ((u - x) / w).powi(2) - ((v - y) / h).powi(2))
        .max(0.)
        .powi(2)
}

pub(crate) fn elevation(x: f32, z: f32) -> f32 {
    let p @ (u, v) = diagram(x, z);
    let bank = shore(p);
    // Gentle launch ramps in metres; the deeper dredged cuts elsewhere
    // have stone revetments. Keep their toes off the bridge landings.
    let east = (z + 6500.).abs().max(5241. - x);
    let south = (x - 3200.).abs().max(z + 8383.);
    let ramp = east.min(south);
    let beach = ((v - 267.) / 15.).clamp(0., 1.) * ((u - 212.) / 16.).clamp(0., 1.);
    let slope = 2.22 + 2.78 * ((ramp - 25.) / 50.).clamp(0., 1.) - 3.4 * beach;
    if bank < 0. {
        return (slope * bank).max(-32.);
    }
    let ridge = hill(p, 26., 63., 26., 28., 298.)
        .max(hill(p, 20., 93., 20., 39., 129.))
        .max(hill(p, 38., 78., 132., 114., 57.))
        .max(hill(p, 36., 138., 66., 56., 27.));
    let orchards = hill(p, 270., 43., 56., 67., 28.).max(hill(p, 291., 65., 37., 42., 17.));
    let bluffs = hill(p, 68., 309., 115., 81., 40.).max(hill(p, 131., 286., 57., 42., 20.));
    let town = hill(p, 143., 148., 48., 43., 17.).max(hill(p, 198., 170., 26., 23., 8.));
    // The saddle between Fullers Lane and Tower Parade drains east to the
    // orchard hollow. Keep the north road and Gilders flyover on their
    // original bench, and end the new spurs inside the regional blend.
    let north = if v < 200. {
        hill(p, 150., 88., 42., 39., 19.)
            .max(hill(p, 187., 119., 68., 53., 26.))
            .max(hill(p, 234., 108., 44., 49., 20.))
            .max(hill(p, 101., 154., 42., 41., 18.))
            .max(hill(p, 137., 177., 25., 20., 9.))
            .max(hill(p, 177., 164., 34., 27., 12.))
            .max(hill(p, 225., 155., 26., 28., 12.))
    } else {
        0.
    };
    let south_bank = if v > 180. {
        // Mariner Lane crests the dune at South Beach Avenue; across the
        // inlet the headland falls away on both sides of Beacon Avenue.
        hill(p, 88., 244., 30., 34., 14.)
            .max(hill(p, 144., 263., 28., 31., 13.))
            .max(hill(p, 185., 299., 43., 34., 16.))
            .max(hill(p, 219., 273., 28., 26., 12.))
            .max(hill(p, 235., 310., 24., 22., 9.))
            .max(hill(p, 261., 227., 35., 26., 11.))
            .max(hill(p, 287., 205., 36., 24., 11.))
    } else {
        0.
    };
    let rise = ridge
        .max(orchards)
        .max(bluffs)
        .max(town)
        .max(north)
        .max(south_bank);
    (12. + rise).min(slope * bank)
}

#[rustfmt::skip]
const LIMIT: &[Point] = &[
    (42.,133.),(52.,81.),(103.,42.),(162.,23.),(209.,27.),(266.,20.),
    (334.,47.),(332.,99.),(263.,131.),(325.,127.),(352.,147.),(347.,211.),(259.,274.),
    (289.,320.),(226.,328.),(145.,325.),(98.,320.),(42.,326.),(34.,249.),
    (68.,192.),(42.,133.),
];

pub(crate) fn district(x: f32, z: f32) -> Option<&'static str> {
    let p @ (u, v) = diagram(x, z);
    if !(34. ..=352.).contains(&u)
        || !(20. ..=328.).contains(&v)
        || distance(p, LIMIT, true) >= 0.
        || shore(p) <= 0.
    {
        return None;
    }
    Some(if v > 205. + (200. - u) * 0.12 || (u < 130. && v > 215.) {
        if u > 263. - (v - 204.) * 0.22 {
            "Sunwake Quays"
        } else if u < 145. + (v - 245.) * 0.3 {
            "Western Bluffs"
        } else if v > 261. - (u - 170.) * 0.23 {
            "South Beach"
        } else {
            "Petrel Gardens"
        }
    } else if u < 93. + (158. - v) * 0.35 {
        "Western Ridge"
    } else if u > 222. + (v - 42.) * 0.16 && v < 135. {
        "Wren Orchard"
    } else if v < 145. - (u - 172.) * 0.09 {
        "Gilders"
    } else if u < 169. + (v - 156.) * 0.13 {
        "Old Town"
    } else if u > 226. - (v - 155.) * 0.21 {
        "Sunwake Quays"
    } else {
        "Clockmarket"
    })
}

#[test]
fn residential_crests_and_flyover_datum() {
    // Follow the three surveyed junctions on each street, not just a
    // summit in an empty parcel between roads.
    for [a, top, b] in [
        [(182, 286), (185, 299), (190, 314)], // Mariner Lane
        [(278, 192), (283, 205), (288, 215)], // Beacon Avenue
    ] {
        let at = |p| {
            let (x, z) = super::world(&p);
            elevation(x, z)
        };
        assert!(at(top) > at(a).max(at(b)) + 3.);
    }
    for x in 3060..=3340 {
        assert_eq!(elevation(x as f32, -4960.), 12.);
    }
}

#[test]
fn tidal_routes_have_no_sills() {
    for channel in [FAIRWAY, MILLRACE, LOCK] {
        for pair in channel.windows(2) {
            let (u, v) = pair[0];
            let (a, b) = pair[1];
            for i in 0..=100 {
                let t = i as f32 / 100.;
                let x = 3200. + (u + (a - u) * t - 200.) * 12.;
                let z = -6500. + (180. - v - (b - v) * t) * 12.;
                assert!(elevation(x, z) < -3. && district(x, z).is_none(), "{x},{z}");
            }
        }
    }
    assert_eq!(district(3200., -6500.), Some("Clockmarket"));
    assert_eq!(elevation(1112., -5096.), 310.);
}
