//! Walk the compiler's surveyed curve, not the straight line between corners.
use super::*;

pub(super) struct Face<'a> {
    road: &'a [Pos],
    stations: Vec<f32>,
}

impl<'a> Face<'a> {
    pub(super) fn new(road: &'a [Pos]) -> Self {
        let mut stations = Vec::with_capacity(road.len());
        stations.push(0.);
        for pair in road.windows(2) {
            stations.push(stations.last().unwrap() + pair[0].dist(pair[1]));
        }
        Self { road, stations }
    }

    pub(super) fn length(&self) -> f32 {
        *self.stations.last().unwrap()
    }

    fn point(&self, at: f32) -> Pos {
        let i = self.stations.partition_point(|&d| d <= at);
        if i == self.road.len() {
            return self.road[i - 1];
        }
        let (a, b) = (self.road[i - 1], self.road[i]);
        let t = (at - self.stations[i - 1]) / (self.stations[i] - self.stations[i - 1]);
        Pos::new(a.x + t * (b.x - a.x), 0., a.z + t * (b.z - a.z))
    }

    fn site(&self, at: f32, side: f32) -> Site {
        // Average the bearing over the facade, so a knot just beneath the
        // door does not dictate the orientation of the entire building.
        let (a, b) = (self.point(at - 9.), self.point(at + 9.));
        let scale = side / a.dist(b).max(0.001);
        let (nx, nz) = ((a.z - b.z) * scale, (b.x - a.x) * scale);
        let p = self.point(at);
        let offset = |q: Pos, d: f32| Pos::new(q.x + d * nx, 0., q.z + d * nz);
        let grade = |q: Pos| terrain::grade(q.x, q.z);
        let along = (grade(offset(a, 13.)) - grade(offset(b, 13.))).abs() / 18.;
        let across = (grade(offset(p, 31.)) - grade(offset(p, 11.))).abs() / 20.;
        Site {
            p,
            nx,
            nz,
            slope: along.hypot(across),
            form: Form::at(offset(p, 22.)),
        }
    }

    pub(super) fn divide(&self, side: f32, street: u32, mut sell: impl FnMut(f32, f32, Site)) {
        // Return the corner splays to the intersection. Subdivide the rest
        // independently on each bank; absorb short remnants into the last
        // garden instead of placing a partial building across the junction.
        const MIN: f32 = 22.;
        let mut left: f32 = 11.;
        let end = self.length() - 11.;
        let mut state = street
            ^ self.road[0].x.to_bits().rotate_left(9)
            ^ self.road[0].z.to_bits()
            ^ side.to_bits();
        while end - left >= MIN {
            state = state.wrapping_mul(1664525).wrapping_add(1013904223);
            let probe = self.site(left + MIN / 2., side);
            let spread = (state >> 16) as f32 / 65536.;
            let width = match probe.form {
                Form::Yard => 39. + spread * 19.,
                _ if probe.hillside() => MIN + spread * 2.5,
                Form::Garden => 23. + spread * 5.,
                Form::Tower => 26. + spread * 5.,
                _ => MIN + spread * 4.,
            };
            let remaining = end - left;
            // Don't strand a 20 m sliver on a compact block when sharing
            // that deficit across the remaining lots buys a full frontage.
            let count = (remaining / width).round().max(1.);
            let width = if remaining < width + MIN {
                if remaining >= 2. * MIN && count >= 2. {
                    remaining / 2.
                } else {
                    remaining
                }
            } else if remaining >= count * MIN {
                width.min(remaining - (count - 1.) * MIN)
            } else {
                width
            };
            let at = left + width / 2.;
            sell(at, width, self.site(at, side));
            left += width;
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Form {
    Tower,
    Market,
    Row,
    Garden,
    Terrace,
    Yard,
    Beach,
    Reserve,
}

impl Form {
    fn at(p: Pos) -> Self {
        match district_at(p) {
            Some("Gilders" | "Assay" | "Eastbank") => Self::Tower,
            Some("Clockmarket" | "Old Redstone" | "Old Town") => Self::Market,
            Some(
                "Bluffs" | "Western Bluffs" | "Western Ridge" | "Copper Heights" | "Ember Rim"
                | "Chalk Mesa",
            ) => Self::Terrace,
            Some("Wren Orchard" | "South Valley" | "Petrel Gardens") => Self::Garden,
            Some("Redstone Quarry" | "Park" | "Greenway") => Self::Reserve,
            Some("Freight Yards" | "Sunwake Quays") => Self::Yard,
            Some("Mill Flats") => Self::Row,
            Some("South Beach") => Self::Beach,
            Some(_) => match zoning(p) {
                Some("Garden Belt" | "Countryside") => Self::Garden,
                Some("Docklands") => Self::Yard,
                Some("Hill Country") => Self::Terrace,
                Some(_) => Self::Row,
                None => Self::Reserve,
            },
            None => Self::Reserve,
        }
    }
}

pub(super) struct Site {
    p: Pos,
    nx: f32,
    nz: f32,
    slope: f32,
    form: Form,
}

impl Site {
    // Short runs up a hill keep both front corners close to the entrance
    // level. The narrower plate leaves a passage between successive cuts.
    fn hillside(&self) -> bool {
        self.form != Form::Yard && (self.slope > 0.04 || self.form == Form::Terrace)
    }

    pub(super) fn fit(self, width: f32, seed: u32) -> Option<House> {
        use Form::*;
        let hillside = self.hillside();
        // Freight plots include truck courts; even a narrow remnant must
        // not turn into a cottage or a downtown high-rise by accident.
        let roll = seed >> 8;
        let (floors, garden, depth, passage) = match self.form {
            Reserve => return None,
            Yard if width < 37. => return None,
            Yard => (2 + roll % 2, 6., 1.24, 6.),
            Terrace => (1 + roll % 3, 1., 0.97, 4.),
            _ if hillside => (1 + roll % 3, 1., 0.97, 4.),
            Garden => (
                if roll % 5 < 3 { 1 } else { 2 + roll % 2 },
                3. + (seed % 6) as f32,
                1.,
                7.,
            ),
            Beach => (2 + roll % 5, 3., 1.03, 4.),
            Tower => (9 + roll % 19, 1., 1.13, 3.5),
            Market => (3 + roll % 5, 0., 1.03, 2.5),
            Row => (2 + roll % 3, 1., 0.99, 2.),
        };
        // Region::add uses a 32*sx by 26*sz reservation, larger than the
        // wall plate. Keep stair and lift clearances even on narrow splits.
        let cottage = floors == 1;
        let sx = ((width - passage) / 32.).clamp(
            if cottage {
                0.65
            } else if floors >= 8 {
                0.76
            } else {
                0.68
            },
            if cottage {
                0.88
            } else if hillside {
                0.9
            } else if self.form == Yard {
                1.7
            } else {
                1.2
            },
        );
        let sz = if cottage { 0.78 } else { depth }
            + ((seed >> 20) % 9) as f32 * if hillside { 0.006 } else { 0.019 };
        let setback = 12.5 + garden + 9. * sz;
        let mut h = House {
            c: Pos::new(
                self.p.x + self.nx * setback,
                0.,
                self.p.z + self.nz * setback,
            ),
            sx,
            sz,
            seed,
            yaw: self.nx.atan2(self.nz),
            floors: floors as i32,
        };
        if reserved(h) || Form::at(h.c) != self.form || !h.modern() {
            return None;
        }
        let gap = road_distance(h.c.x, h.c.z);
        if gap < 9.5 + h.d() / 2. {
            return None;
        }
        // Grade each threshold independently. Foundation() levels the door
        // and feathers back to this datum on the outer landing, not at the
        // centre of a shared slab running through the entire hillside row.
        let landing = h.point(h.layout().entry, 0., -h.d() / 2. - 2.6 * sz);
        if road_distance(landing.x, landing.z) < 8. || terrain::park(landing.x, landing.z) {
            return None;
        }
        h.c.y = terrain::grade(landing.x, landing.z);
        let clear = gap >= 10. + (h.w() / 2.).hypot(h.d() / 2.);
        for u in [-12., 0., 12.] {
            for v in [-9., 0., 9.] {
                let q = h.at(u, 0., v);
                if terrain::park(q.x, q.z)
                    || terrain::ocean(q.x, q.z)
                    || matches!(
                        district_at(q),
                        None | Some("Park" | "Greenway" | "Redstone Quarry")
                    )
                    || (!clear && (u != 0. || v != 0.) && road_distance(q.x, q.z) < 10.)
                    || (terrain::grade(q.x, q.z) - h.c.y).abs() > 3.8
                {
                    return None;
                }
            }
        }
        Some(h)
    }
}
