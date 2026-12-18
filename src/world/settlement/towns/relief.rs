//! Earthworks in the gaps between street frontages. These are surveyed in
//! local metres, not cut from road_distance(): the road index itself needs
//! the settlement survey. All dimensions below include the feathered edges.
use super::bank;

pub(super) fn race_offset(x: f32, z: f32) -> f32 {
    (z + 139. - 34. * (x / 109.).sin()).abs()
}

pub(super) fn earthworks(id: usize, x: f32, z: f32) -> f32 {
    match id {
        // Rookshale: the old log slide runs down from the northern fork.
        // A pair of high shoulders keeps the logs in the trough.
        0 => {
            let along = z - 480.;
            let across = (x + 60. - 0.28 * along).abs();
            bank(76., 43., along.abs())
                * (5. * bank(23., 4., (across - 28.).abs()) - 4. * bank(21., 8., across))
        }
        // Pennant Wick: a deep, lobed basin behind the net sheds with a
        // gravel shelf on the town side. Keep the cliff road on the rim.
        1 => {
            let head = (x + 510.).hypot(1.22 * (z + 58.));
            let mouth = (x + 572.).hypot(0.9 * (z + 81.));
            let d = head.min(mouth + 40.);
            -6. * bank(119., 83., d) - 12. * bank(66., 25., d)
        }
        // Thimblecombe: two narrow drying greens step up the valley wall.
        2 => {
            let along = z + 180.;
            let across = x + 140. + 0.17 * along;
            bank(48., 30., along.abs())
                * (bank(39., 25., across.abs()) * 3.5
                    + bank(-6., -19., across) * bank(-49., -30., across) * 3.)
        }
        // Asterholt: concentric seating banks open south towards the gardens.
        3 => {
            let d = (x - 100.).hypot(z - 580.);
            let seats = bank(17., 32., d) + bank(42., 56., d) + bank(65., 79., d);
            3. * seats * bank(98., 80., d) * bank(541., 583., z)
        }
        // Bellows End: leave haul benches between three successive cuts.
        4 => {
            let d = (x + 310. + 0.16 * (z + 285.)).hypot(1.12 * (z + 285.));
            -9. * bank(114., 94., d) - 8. * bank(76., 56., d) - 7. * bank(41., 24., d)
        }
        // Quince Lees: contour banks hold back the soil in the two big
        // orchard parcels. Their ends stop short of the cart turning space.
        5 => {
            let (u, v) = if x < 250. {
                (x - 20., z - 460.)
            } else {
                (x - 480., z - 300.)
            };
            let row = v + u * (0.23 + 0.001 * u);
            let ridge = (row.abs() - 32.).abs().min(row.abs());
            2.5 * bank(65., 40., u.abs()) * bank(14., 4., ridge)
        }
        // Larkspindle: a forebay and narrowing tailrace between the two
        // mill bridges, well south of the pass's vertical curve.
        6 => {
            let bed = race_offset(x, z);
            let reach = bank(10., 52., x) * bank(190., 146., x);
            -6. * reach * bank(24. + 24. * bank(155., 62., x), 10., bed)
        }
        // Fallowglass: raised ballast between the loading roads. Break the
        // embankment at the goods crossings rather than lifting the streets.
        7 => {
            let along = (z - 164.).abs().min((z + 145.).abs()).min((z + 257.).abs());
            2.2 * bank(15., 6., (x - 52.).abs()) * bank(31., 15., along)
        }
        // Plover Ness: twin slip cuts with a shingle spine between them.
        8 => {
            let across = x - 380. + 0.18 * (z + 456.);
            let slips = bank(19., 7., (across.abs() - 23.).abs());
            -6. * slips * bank(58., 23., (z + 456.).abs())
        }
        // Briar Post: bank and ditch of the old oval exercise paddock.
        9 => {
            let d = (x + 60.).hypot(1.38 * (z + 420.));
            3.5 * bank(14., 3., (d - 45.).abs()) - 2. * bank(11., 1., (d - 26.).abs())
        }
        _ => unreachable!(),
    }
}
