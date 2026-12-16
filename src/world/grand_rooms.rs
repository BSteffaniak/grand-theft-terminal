//! Commission-specific joinery and interior structure. All dimensions are metres;
//! bases are measured up from the occupied plate, never from street level.
use super::{House, Landmark, Rect, fitout::Fixture};
use crate::model::Shape;

const OAK: u32 = 0x975936;
const INK: u32 = 0x263643;
const BRASS: u32 = 0xd99b47;
const LIGHT: u32 = 0xffdf98;
const STONE: u32 = 0xd7c7ab;
const JADE: u32 = 0x246963;
const RED: u32 = 0xb53e2d;
const SIDES: [f32; 2] = [-1., 1.];

pub(super) fn visit(h: House, f: i32, emit: impl FnMut(Fixture)) {
    if !(0..h.floors).contains(&f) {
        return;
    }
    let layout = h.layout();
    let mut room = Room {
        plate: h.plate(f),
        rise: h.rise(f),
        entry: layout.entry,
        cores: [layout.stair, layout.lift, layout.second],
        court: layout.court,
        service: layout.service,
        emit,
    };
    match h.landmark() {
        Some(Landmark::Crown) => room.crown(f),
        Some(Landmark::Guild) => room.guild(f),
        Some(Landmark::Works) => room.works(),
        Some(Landmark::Glass) => room.glass(),
        Some(Landmark::Court) => room.lantern(f),
        Some(Landmark::Hotel) => room.hotel(f),
        None => (),
    }
}

struct Room<F> {
    plate: Rect,
    rise: f32,
    entry: f32,
    cores: [Option<Rect>; 3],
    court: Option<Rect>,
    service: (f32, f32),
    emit: F,
}

impl<F: FnMut(Fixture)> Room<F> {
    // Reserve whole furniture groups, including their upper pieces, or omit
    // them together. Keep landings clear beyond both ends of the flights.
    fn fits(&self, Rect(x, z, w, d): Rect) -> bool {
        let Rect(px, pz, pw, pd) = self.plate;
        let overlaps = |Rect(a, b, c, e): Rect, dx: f32, dz: f32| {
            (x - a).abs() < (w + c) * 0.5 + dx && (z - b).abs() < (d + e) * 0.5 + dz
        };
        (x - px).abs() + w * 0.5 < pw * 0.5 - 0.3
            && z - d * 0.5 >= pz - pd * 0.5 + 3.3
            && z + d * 0.5 < pz + pd * 0.5 - 0.3
            && (x - self.entry).abs() >= w * 0.5 + 1.2
            && !self
                .cores
                .iter()
                .flatten()
                .any(|&r| overlaps(r, 1.35, 2.3) || (z < r.1 && (x - r.0).abs() < w * 0.5 + 1.2))
            && !self.court.is_some_and(|r| overlaps(r, 1.8, 1.8))
            && !overlaps(Rect(self.service.0, self.service.1, 2.4, 2.4), 0., 0.)
    }

    fn piece(&mut self, rect: Rect, base: f32, height: f32, color: u32, shape: Shape) {
        (self.emit)(Fixture {
            usage: None,
            rect,
            base,
            height,
            color,
            shape,
            solid: base < 2.1,
        });
    }
    // A desktop object belongs to the supporting solid, never to the
    // resident stop list. No second obstacle at the errand approach.
    fn detail(&mut self, rect: Rect, base: f32, height: f32, color: u32, shape: Shape) {
        (self.emit)(Fixture {
            usage: None,
            rect,
            base,
            height,
            color,
            shape,
            solid: false,
        });
    }

    fn folio(&mut self, x: f32, z: f32, base: f32, binding: u32) {
        self.detail(Rect(x, z, 0.63, 0.42), base, 0.09, binding, Shape::Bevel);
        for side in SIDES {
            self.detail(
                Rect(x + side * 0.15, z, 0.28, 0.36),
                base + 0.09,
                0.04,
                0xffeed0,
                Shape::Box,
            );
        }
    }

    fn tea_service(&mut self, x: f32, z: f32, base: f32) {
        self.detail(Rect(x, z, 1.15, 0.59), base, 0.05, RED, Shape::Bevel);
        self.detail(Rect(x, z, 0.39, 0.39), base + 0.05, 0.24, JADE, Shape::Drum);
        self.detail(
            Rect(x, z, 0.36, 0.36),
            base + 0.29,
            0.12,
            BRASS,
            Shape::Dome,
        );
        for side in SIDES {
            self.detail(
                Rect(x + side * 0.39, z, 0.18, 0.18),
                base + 0.05,
                0.13,
                STONE,
                Shape::Drum,
            );
        }
    }

    fn block(&mut self, r: Rect, y: f32, h: f32, c: u32) {
        self.piece(r, y, h, c, Shape::Box);
    }
    fn bench(&mut self, x: f32, z: f32, w: f32, back: f32, c: u32) {
        self.piece(Rect(x, z, w, 0.61), 0., 0.45, c, Shape::Bevel);
        self.block(Rect(x, z + back * 0.25, w, 0.11), 0.45, 0.45, c);
    }
    fn table(&mut self, x: f32, z: f32, w: f32, c: u32) {
        self.block(Rect(x, z, w * 0.55, 0.45), 0., 0.66, INK);
        self.piece(Rect(x, z, w, 1.), 0.66, 0.08, c, Shape::Bevel);
        for s in SIDES {
            self.bench(x, z + s, w - 0.32, s, JADE);
        }
    }
    fn desk(&mut self, x: f32, z: f32, w: f32, c: u32) {
        self.block(Rect(x, z, w - 0.2, 0.7), 0., 0.81, c);
        self.block(Rect(x, z, w, 0.9), 0.81, 0.09, STONE);
        self.block(Rect(x - 0.6, z, 0.1, 0.14), 0.9, 0.18, INK);
        self.block(Rect(x - 0.6, z, 0.56, 0.08), 1.08, 0.33, INK);
    }
    fn pendant(&mut self, x: f32, z: f32, y: f32, top: f32, c: u32) {
        self.block(Rect(x, z, 0.06, 0.06), y + 0.48, top - y - 0.48, INK);
        self.piece(Rect(x, z, 0.45, 0.45), y, 0.48, c, Shape::Drum);
    }
    fn bed(&mut self, x: f32, z: f32, c: u32) {
        self.block(Rect(x, z, 1.65, 2.05), 0., 0.34, OAK);
        self.piece(Rect(x, z, 1.65, 2.05), 0.34, 0.19, 0xf4e6d1, Shape::Bevel);
        self.block(Rect(x, z - 0.32, 1.67, 1.4), 0.53, 0.08, c);
        self.piece(
            Rect(x, z + 0.7, 1.35, 0.42),
            0.53,
            0.12,
            STONE,
            Shape::Bevel,
        );
    }
    fn tree(&mut self, x: f32, z: f32, y: f32, h: f32) {
        self.piece(Rect(x, z, 0.28, 0.28), y, h, 0x69503b, Shape::Column);
        self.piece(
            Rect(x, z, 2.7, 2.7),
            y + h - 0.25,
            1.55,
            0x428659,
            Shape::Palm,
        );
    }

    fn crown(&mut self, f: i32) {
        let Rect(_, _, w, d) = self.plate;
        if f == 0 {
            // Low glass windbreak, then a succession of paired fluted piers
            // framing the reception islands and indoor winter garden.
            for s in SIDES {
                let x = self.entry + s * 3.;
                if self.fits(Rect(x, -26., 0.3, 5.)) {
                    self.piece(Rect(x, -26., 0.16, 5.), 0., 3.3, 0x79bac4, Shape::Glass);
                    self.block(Rect(x, -26., 0.3, 5.), 3.3, 0.2, BRASS);
                }
                for z in [-22., -10., 2., 14., 26.] {
                    let x = 12. * s;
                    if self.fits(Rect(x, z, 2., 2.)) {
                        self.piece(Rect(x, z, 1.2, 1.2), 0., 7.25, STONE, Shape::Column);
                        self.block(Rect(x, z, 2., 2.), 7.25, 0.5, BRASS);
                    }
                }
                if self.fits(Rect(6. * s, -16., 7., 3.)) {
                    self.desk(6. * s, -17., 6.8, JADE);
                    self.folio(6. * s + 0.48, -17.12, 0.9, INK);
                    self.bench(6. * s, -15.4, 2.4, 1., INK);
                    self.pendant(6. * s, -17., 3., self.rise, LIGHT);
                }
                for x in [6. * s, 27. * s] {
                    for z in [1., 12., 23.] {
                        if self.fits(Rect(x, z, 6., 7.)) {
                            self.piece(Rect(x, z, 4., 4.), 0., 0.56, STONE, Shape::Drum);
                            self.tree(x, z, 0.56, 4.2);
                            self.bench(x, z - 2.7, 3.6, 1., JADE);
                        }
                    }
                }
            }
            return;
        }
        // Four-sided circulation around a short records/service spine. The
        // two perimeter banks shrink independently at the tower shoulders.
        for s in SIDES {
            if self.fits(Rect(4. * s, 0., 4., 7.)) {
                self.block(Rect(4. * s, 0., 4., 7.), 0., self.rise - 0.2, INK);
                self.block(Rect(4. * s, -3.55, 3.4, 0.12), 1.15, 0.38, BRASS);
            }
            let bays = ((w * 0.5 - 2.) / 9.) as i32;
            for i in 0..bays {
                let x = s * (6.5 + i as f32 * 9.);
                for side in SIDES {
                    let z = side * (d * 0.5 - 6.8);
                    if !self.fits(Rect(x, z, 8.9, 6.8)) {
                        continue;
                    }
                    if i == 0 || f == 1 || f % 9 == 0 {
                        self.block(Rect(x - 4.3, z, 0.16, 6.8), 0., self.rise - 0.2, STONE);
                        // Close the meeting room at the rear and far end;
                        // approach through the offset gap in the glass.
                        self.block(Rect(x + 4.3, z, 0.16, 6.8), 0., self.rise - 0.2, STONE);
                        self.block(
                            Rect(x, z + side * 3.32, 8.6, 0.16),
                            0.,
                            self.rise - 0.2,
                            STONE,
                        );
                        self.piece(
                            Rect(x - 1.1, z - side * 3.3, 6.4, 0.14),
                            0.,
                            2.65,
                            0x729eaf,
                            Shape::Glass,
                        );
                        self.table(x, z, 4.2, OAK);
                        if f == 3 && side > 0. {
                            self.folio(x + 1.48, z, 0.74, INK);
                        }
                        self.block(Rect(x, z, 4., 0.25), self.rise - 0.38, 0.2, LIGHT);
                    } else {
                        for dz in [-1.6, 1.6] {
                            self.desk(x, z + dz, 4.8, INK);
                            self.bench(x, z + dz + 1., 1.1, 1., JADE);
                        }
                    }
                }
            }
        }
    }

    // Vierendeel trusses: deep paired chords, open rectangular panels. The
    // hall and shed use different panel counts to suit their clear spans.
    fn truss(&mut self, x: f32, z: f32, span: f32, panels: i32, c: u32) {
        let top = self.rise - 0.2;
        for y in [top - 2., top - 0.24] {
            self.block(Rect(x, z, 0.44, span), y, 0.24, c);
        }
        for i in 0..=panels {
            let offset = (span - 0.32) * (i as f32 / panels as f32 - 0.5);
            self.block(Rect(x, z + offset, 0.32, 0.32), top - 1.76, 1.52, c);
        }
    }

    fn works(&mut self) {
        // Leave the entire east-west crane road between the two rack lines.
        for x in [-60., -45., -30., -15., -2., 2., 15., 30., 45., 60.] {
            self.truss(x, 0., 73., 12, INK);
            for s in SIDES {
                self.block(Rect(x, 23. * s, 0.7, 0.7), 0., 13.8, INK);
                self.block(Rect(x, 23. * s, 0.78, 0.78), 0., 1.25, BRASS);
                self.pendant(x, 9. * s, 9., 13.8, LIGHT);
            }
        }
        for s in SIDES {
            self.block(Rect(0., 22.4 * s, 136., 0.58), 10., 0.7, BRASS);
            self.block(Rect(0., 23. * s, 136., 0.82), 9.5, 0.5, INK);
            for i in -4..4 {
                let x = (i as f32 + 0.5) * 15.;
                // Paint is not an obstacle; pallets and their loads are.
                for dx in [-5., 5.] {
                    (self.emit)(Fixture {
                        usage: None,
                        rect: Rect(x + dx, s * 13., 0.14, 12.),
                        base: 0.01,
                        height: 0.012,
                        color: BRASS,
                        shape: Shape::Box,
                        solid: false,
                    });
                }
                for j in 0..(2 + (i + 4) % 3) {
                    let a = x - 3. + j as f32 * 2.;
                    let b = s * (10. + (j % 2) as f32 * 3.);
                    self.block(Rect(a, b, 1.2, 1.), 0., 0.15, OAK);
                    self.piece(
                        Rect(a, b, 1.14, 0.96),
                        0.15,
                        1. + 0.55 * (j % 2) as f32,
                        if j == 0 { JADE } else { 0xbd8151 },
                        Shape::Bevel,
                    );
                }
                if s > 0. || i >= 0 {
                    for dx in [-5., 0., 5.] {
                        self.block(Rect(x + dx, 29. * s, 0.23, 2.), 0., 6., INK);
                    }
                    for y in [0.25, 2.25, 4.25] {
                        self.block(Rect(x, 29. * s, 10., 2.), y, 0.16, 0xc35429);
                        self.block(Rect(x - 2.5, 29. * s, 3.5, 1.6), y + 0.16, 1.3, STONE);
                    }
                }
            }
        }
        // The bridge rides the runway beams above the full-width clear aisle.
        for x in [-37.5, 22.5] {
            for dx in SIDES {
                self.block(Rect(x + dx, 0., 0.55, 45.5), 10.7, 0.95, BRASS);
            }
            self.block(Rect(x, 4., 3., 2.6), 11.65, 0.65, INK);
            self.block(Rect(x, 4., 0.11, 0.11), 6.4, 5.25, INK);
            self.block(Rect(x, 4., 2.8, 0.55), 6., 0.4, BRASS);
        }
        // Glazed dispatch cage on the personnel side under a deep canopy.
        for x in [-54., -42., -30., -18.] {
            self.block(Rect(x, -30., 11.98, 8.), 3.5, 0.38, INK);
            for dx in [-5.8, 5.8] {
                self.block(Rect(x + dx, -26.2, 0.3, 0.3), 0., 3.5, INK);
            }
            self.block(Rect(x, -33.8, 12., 0.28), 0., 3.5, JADE);
            self.piece(
                Rect(x - 1.4, -26.2, 8.4, 0.15),
                0.,
                3.5,
                0x669da8,
                Shape::Glass,
            );
            self.desk(x, -28., 3.5, OAK);
            self.folio(x + 1., -28., 0.9, BRASS);
            self.bench(x, -29.2, 1., -1., INK);
        }
    }

    fn guild(&mut self, f: i32) {
        // A cross hall in front of the court; a two-storey colonnade and
        // reading gallery follow its returns rather than bridging the void.
        for s in SIDES {
            for z in [-6., 0., 6., 12.] {
                let x = s * 16.;
                if !self.fits(Rect(x, z, 1.6, 1.6)) {
                    continue;
                }
                self.piece(Rect(x, z, 1.15, 1.15), 0., 0.55, STONE, Shape::Drum);
                self.piece(
                    Rect(x, z, 0.74, 0.74),
                    0.55,
                    self.rise - 1.3,
                    STONE,
                    Shape::Column,
                );
                self.block(Rect(x, z, 1.58, 1.58), self.rise - 0.75, 0.45, OAK);
            }
            self.block(Rect(s * 16., 3., 1., 23.), self.rise - 0.3, 0.3, OAK);
            // Bear the trusses on two continuous wall plates. The outer posts
            // sit just beyond the ends of the benches, outside the crosswalk.
            for z in [-18.35, -8.2] {
                self.block(Rect(s * 14., z, 28., 0.55), self.rise - 2.6, 0.4, OAK);
                for x in [1.85, 16., 26.] {
                    self.block(Rect(x * s, z, 0.55, 0.55), 0., self.rise - 2.6, STONE);
                }
            }
            for x in [5., 12., 19., 26.] {
                if f == 0 && s < 0. && x < 15. {
                    continue;
                }
                self.truss(x * s, -14., 12., 4, OAK);
                self.pendant(
                    x * s,
                    -14.,
                    if f == 0 { 5. } else { 2.7 },
                    self.rise - 2.,
                    LIGHT,
                );
            }
            if f == 0 {
                for x in [5., 13., 21.] {
                    for z in [-17., -15.2, -13.4, -11.6] {
                        self.bench(s * x, z, 5.9, -1., OAK);
                    }
                }
                self.block(Rect(8. * s, -8.8, 10., 1.25), 0., 0.48, STONE);
                self.block(Rect(8. * s, -8.8, 1.25, 0.79), 0.48, 1., OAK);
                self.block(Rect(8. * s, -8.8, 1.48, 0.98), 1.48, 0.1, BRASS);
                self.folio(8. * s, -8.8, 1.58, RED);
                // Box gallery cantilevered from the aisle piers.
                self.block(Rect(18. * s, 3., 5., 20.), 4.3, 0.5, OAK);
                for z in [-6., 0., 6., 12.] {
                    self.block(Rect(18. * s, z, 4.8, 0.5), 3.85, 0.45, OAK);
                }
                for edge in [15.6, 20.4] {
                    self.block(Rect(edge * s, 3., 0.18, 20.), 4.8, 1., RED);
                    self.block(Rect(edge * s, 3., 0.25, 20.), 5.8, 0.12, BRASS);
                }
                for z in [-3., 4., 11.] {
                    self.table(22. * s, z, 4., OAK);
                }
            } else {
                for x in [5., 13., 21.] {
                    if s > 0. || x > 15. {
                        self.table(s * x, -14., 5., OAK);
                        self.folio(s * x, -14., 0.74, RED);
                    }
                }
                for z in [-4., 1., 6., 11.] {
                    self.block(Rect(16. * s, z, 0.34, 3.), 0., 0.95, OAK);
                    self.bench(17.5 * s, z, 1.8, 1., RED);
                }
            }
            for x in [5., 12., 19., 25.] {
                if !self.fits(Rect(s * x, 18., 5., 4.)) {
                    continue;
                }
                if f == 0 {
                    self.table(x * s, 18., 4., OAK);
                } else {
                    for z in [16.5, 19.5] {
                        self.block(Rect(x * s, z, 4.8, 0.6), 0., 2.45, OAK);
                        for y in [0.45, 1.1, 1.75] {
                            self.block(Rect(x * s, z, 4.5, 0.68), y, 0.4, JADE);
                        }
                    }
                }
            }
        }
    }

    fn glass(&mut self) {
        // Corbelled iron ribs spring from the ends of the growing beds. Their
        // shoulders carry two continuous purlins below the central lantern.
        for x in [-44., -33., -22., -11., -1.6, 1.6, 11., 22., 33., 44.] {
            self.block(Rect(x, 0., 0.34, 14.4), 13.3, 0.45, JADE);
            for s in SIDES {
                self.block(Rect(x, 25. * s, 0.46, 0.46), 0., 7., JADE);
                for (z, y) in [(22., 7.), (16., 9.1), (10., 11.2)] {
                    self.block(Rect(x, s * z, 0.36, 6.4), y, 0.4, JADE);
                    self.block(Rect(x, s * (z - 3.), 0.36, 0.36), y + 0.4, 1.7, JADE);
                }
            }
        }
        for s in SIDES {
            self.block(Rect(0., s * 19., 99., 0.48), 9.5, 0.4, STONE);
            for i in 0..4 {
                let x = (5.5 + 11. * i as f32) * s;
                for j in -2..=2 {
                    let z = 12. * j as f32;
                    let y = 0.42 + 0.24 * (j as f32).abs();
                    self.piece(Rect(x, z, 7., 8.), 0., y, 0xad7454, Shape::Bevel);
                    self.block(Rect(x, z, 6.5, 7.5), y, 0.12, 0x453d29);
                    self.tree(x, z, y + 0.12, if j == 0 { 8. } else { 4. });
                    for dx in SIDES {
                        self.piece(
                            Rect(x + dx * 1.7, z + dx * 2., 2.7, 2.7),
                            y + 0.12,
                            1.4,
                            if i % 2 == 0 { 0x71a24a } else { JADE },
                            Shape::Dome,
                        );
                    }
                }
            }
            // Low propagation wing and potting tables on the outside aisles.
            for z in [-24., -12., 0., 12., 24.] {
                self.block(Rect(50. * s, z, 7., 0.6), 3.6, 0.4, STONE);
                self.block(Rect(47. * s, z, 0.6, 0.6), 0., 3.6, STONE);
                self.block(Rect(53. * s, z, 0.6, 0.6), 0., 3.6, STONE);
                self.block(Rect(50. * s, z, 3., 1.2), 0., 0.9, OAK);
                for k in -1..=1 {
                    let a = 50. * s + k as f32;
                    self.piece(Rect(a, z, 0.68, 0.68), 0.9, 0.33, 0xad7454, Shape::Drum);
                    self.detail(Rect(a, z, 0.68, 0.68), 1.23, 0.43, 0x8cb950, Shape::Dome);
                }
                self.bench(50. * s, z + 3., 3., 1., OAK);
            }
        }
    }

    fn lantern(&mut self, f: i32) {
        // The two banks face the ring walk. A gap between the first pair
        // continues the approach straight to the opening in the court wall.
        for s in SIDES {
            for (z, dir) in [(-20., 1.), (22., -1.)] {
                for i in 0..5 {
                    let x = s * (5. + 7.5 * i as f32);
                    if !self.fits(Rect(x, z, 7.5, 11.)) {
                        continue;
                    }
                    let front = z + dir * 4.;
                    if i == 0 {
                        // Close the end tenancy against the public passage.
                        self.block(Rect(x - s * 3.65, z, 0.17, 8.), 0., self.rise - 0.2, OAK);
                    }
                    self.block(Rect(x + s * 3.65, z, 0.17, 8.), 0., self.rise - 0.2, OAK);
                    self.block(Rect(x, z - dir * 4., 7.5, 0.16), 0., self.rise - 0.2, OAK);
                    self.block(
                        Rect(x + s, front, 5.45, 0.16),
                        0.,
                        2.4,
                        if i % 2 == 0 { JADE } else { RED },
                    );
                    self.block(Rect(x, front, 7.5, 0.44), 2.4, 0.35, OAK);
                    self.pendant(x - s * 2.6, front + dir * 0.7, 2.35, self.rise, RED);
                    if f == 0 {
                        // Cut a pantry off the tea bar. The passage beside the
                        // screen leads to the prep bench, not a dead-end shelf.
                        if i == 0 && dir > 0. {
                            self.block(Rect(s * 5.54, -21.52, 1.08, 0.14), 0., 2.3, OAK);
                            self.block(Rect(s * 5., -21.52, 7.32, 0.14), 2.3, 0.32, RED);
                        }
                        // Tea bar, storage jars and a separate prep bench.
                        self.block(Rect(x + s * 1.4, z, 0.8, 5.), 0., 0.9, OAK);
                        for k in -1..=1 {
                            self.piece(
                                Rect(x + s * 1.4, z + k as f32, 0.43, 0.43),
                                0.9,
                                0.55,
                                STONE,
                                Shape::Drum,
                            );
                        }
                        self.block(Rect(x - s, z - dir * 3.4, 4., 0.9), 0., 0.9, INK);
                        if i == 0 && dir > 0. {
                            self.tea_service(x - s, z - dir * 3.4, 0.9);
                        }
                    } else if f == 1 {
                        self.table(x, z, 2.8, OAK);
                    } else {
                        self.bed(x + s * 1.6, z, RED);
                        self.block(Rect(x - s * 2.9, z, 0.65, 2.), 0., 2.2, OAK);
                    }
                }
            }
            for z in [-9., -2., 5., 12.] {
                let x = 20. * s;
                self.block(Rect(x, z, 0.4, 0.4), 0., self.rise - 0.2, RED);
                self.block(Rect(x, z, 1.6, 0.45), self.rise - 0.55, 0.35, OAK);
                self.pendant(x + s, z, 2.4, self.rise, LIGHT);
                self.table(s * 25., z, 3.2, OAK);
                if f == 0 {
                    self.block(Rect(34. * s, z, 5., 1.3), 0., 0.9, INK);
                    if z == -9. {
                        self.tea_service(s * 24.2, z, 0.74);
                    }
                    for dx in SIDES {
                        self.piece(
                            Rect(34. * s + dx, z, 1., 1.),
                            0.9,
                            1.,
                            0x9f633a,
                            Shape::Drum,
                        );
                    }
                } else {
                    self.desk(34. * s, z, 3., OAK);
                }
            }
        }
    }

    fn hotel(&mut self, f: i32) {
        if f == 0 {
            // Keep the valley wall low and the entry sightline uninterrupted.
            self.desk(-10., -9., 8., OAK);
            // Pigeonholes and a sealed letter on the guest side.
            for i in 0..3 {
                let y = 0.9 + i as f32 * 0.24;
                self.detail(Rect(-12.52, -9., 1.62, 0.56), y, 0.24, OAK, Shape::Box);
                for x in [-13., -12.52, -12.04] {
                    self.detail(Rect(x, -9.29, 0.4, 0.03), y + 0.04, 0.16, INK, Shape::Box);
                }
            }
            self.detail(
                Rect(-10., -9.2, 0.48, 0.27),
                0.9,
                0.04,
                0xffeed0,
                Shape::Box,
            );
            self.detail(Rect(-10., -9.2, 0.09, 0.09), 0.94, 0.03, RED, Shape::Drum);
            self.bench(-10., -7.6, 3., 1., RED);
            for i in -5i32..=5 {
                let x = i as f32 * 12.;
                self.block(Rect(x, 1., 0.55, 27.), 5.35, 0.45, OAK);
                for z in [-10., 12.] {
                    self.block(Rect(x, z, 0.62, 0.62), 0., 5.35, OAK);
                }
                self.pendant(x, 1., 3., 5.35, LIGHT);
                if i.abs() >= 2 {
                    self.table(x, -6., 4., OAK);
                    self.table(x, 7., 4., OAK);
                } else {
                    self.bench(x, 6., 4., -1., JADE);
                    self.block(Rect(x, 7.5, 2.8, 0.85), 0., 0.4, OAK);
                }
            }
            for x in [-41., 7., 43.] {
                self.block(Rect(x, 0., 3.4, 1.45), 0., self.rise - 0.2, STONE);
                self.block(Rect(x, -0.78, 2.4, 0.15), 0., 1.3, INK);
                self.block(Rect(x, -0.9, 1.8, 0.16), 0.12, 0.5, 0xe6792b);
            }
            return;
        }
        // Rear-facing guest bays have an offset 1.3 m door, a screened
        // wardrobe and a writing ledge; the top floor pairs bays into suites.
        let pitch = if f == 5 { 10. } else { 5. };
        let n = if f == 5 { 7 } else { 14 };
        for i in -n..n {
            let x = (i as f32 + 0.5) * pitch;
            if !self.fits(Rect(x, 11.5, pitch, 7.)) {
                continue;
            }
            let left = x - pitch * 0.5;
            for dx in [0.07, pitch - 0.07] {
                self.block(Rect(left + dx, 11.9, 0.14, 7.8), 0., 3.4, STONE);
            }
            self.block(Rect(x + 0.75, 8., pitch - 1.5, 0.18), 0., 3.4, STONE);
            self.block(Rect(left + 0.8, 8., 1.36, 0.18), 2.2, 1.2, OAK);
            self.block(Rect(left + 3.3, 8.55, 2.2, 0.8), 0., 2.25, OAK);
            self.bed(left + 3.1, 12.8, if i % 2 == 0 { JADE } else { RED });
            self.block(Rect(left + 0.48, 12.8, 0.64, 1.9), 0., 0.74, OAK);
            if f == 5 {
                self.table(x + 2.4, 12., 2.8, OAK);
                // Writing mat, lamp and shade; leave the middle for mail.
                let a = left + 0.48;
                self.detail(Rect(a, 12.8, 0.53, 0.8), 0.74, 0.025, JADE, Shape::Box);
                self.detail(Rect(a, 13.4, 0.09, 0.09), 0.74, 0.37, BRASS, Shape::Column);
                self.detail(Rect(a, 13.4, 0.41, 0.41), 1.11, 0.23, LIGHT, Shape::Dome);
            }
        }
        for i in -5i32..=5 {
            let x = i as f32 * 12.;
            if !self.fits(Rect(x, -5., 9., 10.)) {
                continue;
            }
            self.block(Rect(x - 4., -6., 0.22, 8.), 0., 2.6, OAK);
            self.table(x, -8., 3., OAK);
            self.bench(x, -2., 3.6, -1., JADE);
            self.pendant(x, -8., 2.35, self.rise, LIGHT);
        }
    }
}

#[test]
fn occupied_plates_keep_their_approaches() {
    let sites = super::plan::sites();
    assert_eq!(sites.len(), 6);
    for &h in sites {
        let plan = h.layout();
        for f in 0..h.floors {
            let Rect(cx, cz, width, depth) = h.plate(f);
            let mut furnished = false;
            visit(h, f, |part| {
                let Rect(x, z, w, d) = part.rect;
                let label = (h.landmark(), f, x, z, w, d);
                assert!(
                    w > 0. && d > 0. && part.height > 0. && part.base >= 0.,
                    "{label:?}"
                );
                assert!(part.base + part.height <= h.rise(f) + 0.001, "{label:?}");
                assert!(
                    (x - cx).abs() + w / 2. <= width / 2. && (z - cz).abs() + d / 2. <= depth / 2.,
                    "{label:?}"
                );
                for Rect(a, b, c, e) in [plan.stair, plan.lift, plan.second, plan.court]
                    .into_iter()
                    .flatten()
                {
                    assert!(
                        (x - a).abs() >= (w + c) / 2. || (z - b).abs() >= (d + e) / 2.,
                        "{label:?}"
                    );
                }
                if part.solid {
                    furnished = true;
                    assert!((x - plan.entry).abs() >= w / 2. + 1.2, "{label:?}");
                    assert!(z - d / 2. >= cz - depth / 2. + 3.2, "{label:?}");
                }
            });
            assert!(furnished, "{:?} level {f}", h.landmark());
        }
    }
}

#[test]
fn errand_joinery_is_supported_without_blocking_approaches() {
    for (site, f, x, z) in [
        (Landmark::Crown, 0, 6., -18.2),
        (Landmark::Works, 0, -15.4, -28.),
        (Landmark::Guild, 1, 21., -12.),
        (Landmark::Court, 0, 4., -22.2),
        (Landmark::Glass, 0, 50., -13.4),
        (Landmark::Hotel, 5, -38.6, 12.8),
    ] {
        let &h = super::plan::sites()
            .iter()
            .find(|h| h.landmark() == Some(site))
            .unwrap();
        let mut surfaces = Vec::new();
        let mut dressed = false;
        visit(h, f, |item| {
            if item.solid {
                assert!(!item.rect.hits(x, z), "{site:?}");
                surfaces.push((item.rect, item.base + item.height));
            } else {
                let Rect(u, v, w, d) = item.rect;
                if item.base < 1.7 && (u - x).hypot(v - z) < 2.2 {
                    assert!(
                        surfaces.iter().any(|&(Rect(a, b, r, t), y)| {
                            (u - a).abs() + w * 0.5 <= r * 0.5 + 0.001
                                && (v - b).abs() + d * 0.5 <= t * 0.5 + 0.001
                                && y <= item.base + 0.001
                        }),
                        "{site:?} {:?}",
                        item.rect
                    );
                    dressed = true;
                }
            }
        });
        assert!(dressed, "{site:?}");
    }
}
