use super::*;

fn lot() -> House {
    House {
        c: Pos::new(-925., 11., 515.),
        sx: 1.1,
        sz: 1.,
        yaw: 0.43,
        seed: 0,
        floors: 1,
    }
}

#[test]
fn garage_run_leaves_the_whole_opening_clear() {
    let h = lot();
    let (x, width) = h.rear_gate().unwrap();
    let mut out = Vec::new();
    emit(h, h.point(x, h.y(0), h.d() * 0.5 + 4.), &mut out);
    let mut ledge = false;
    for b in out {
        let (u, z) = h.metric(b.pos);
        if z < h.d() * 0.5
            || b.pos.y - (b.size.y + b.size.z * b.pitch.sin().abs()) * 0.5 >= h.y(0) + 2.3
        {
            continue;
        }
        assert!((u - x).abs() >= (width + b.size.x) * 0.5 - 0.002, "{b:?}");
        ledge |= b.size.x > 1. && b.size.z > 0.5;
    }
    assert!(ledge);
}

#[test]
fn bay_sections_are_distinct_and_leave_daylight_between_piers() {
    use Family::*;
    let h = House { floors: 3, ..lot() };
    for side in SIDES {
        let mut sections = std::collections::HashSet::new();
        for family in [
            Home, Flats, Shop, Office, Hall, Industrial, Hotel, Clinic, Campus,
        ] {
            let mut out = Vec::new();
            let mut street = Street {
                h,
                family,
                style: h.style(),
                range: 3.,
                key: 0,
                out: &mut out,
            };
            let (_, pitch, pier) = street.grid(h.w());
            street.bays(side, 1, None);
            assert!((1..=4).contains(&out.len()));
            let domestic = matches!(family, Home | Flats | Hotel);
            let sill = h.y(1) + if domestic { 0.83 } else { 0.68 };
            let head = h.y(2) - if domestic { 0.60 } else { 0.48 };
            let mut section = Vec::new();
            for b in out {
                let (x, z) = h.metric(b.pos);
                assert!(z * side > h.d() * 0.5);
                let half =
                    (b.size.y + b.size.x * b.roll.sin().abs() + b.size.z * b.pitch.sin().abs())
                        * 0.5;
                if b.pos.y + half > sill + 0.002 && b.pos.y - half < head - 0.002 {
                    let offset = x + (h.w() - pier) * 0.5;
                    let miss = (offset - (offset / pitch).round() * pitch).abs();
                    assert!(
                        miss + b.size.x * 0.5 <= pier * 0.5 + 0.002,
                        "{family:?}: {b:?}"
                    );
                }
                section.push((
                    b.shape as u32,
                    b.size.x.to_bits(),
                    b.size.y.to_bits(),
                    b.size.z.to_bits(),
                ));
            }
            assert!(sections.insert(section), "{family:?}");
        }
    }
}

#[test]
fn terracotta_shelves_alternate_but_skip_the_tenant_bonnet() {
    let h = House {
        c: Pos::new(105., 0., 362.),
        floors: 2,
        ..lot()
    };
    for key in [0, 1] {
        let mut out = Vec::new();
        let mut street = Street {
            h,
            family: Family::Home,
            style: h.style(),
            range: 3.,
            key,
            out: &mut out,
        };
        let (n, pitch, _) = street.grid(h.w());
        street.elevation(-1., h.y(1));
        let mut pots = vec![0; n as usize];
        for b in out.iter().filter(|b| matches!(b.shape, Shape::Drum)) {
            let (x, _) = h.metric(b.pos);
            let bay = (x / pitch + n as f32 * 0.5).floor() as usize;
            pots[bay] += 1;
        }
        for (i, count) in pots.into_iter().enumerate() {
            let dressed = i != 0 && i % 2 == key as usize;
            assert_eq!(count, if dressed { 2 } else { 0 }, "bay {i}, key {key}");
        }
    }
}
