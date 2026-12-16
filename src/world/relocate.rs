//! Checkpoint anchors are absolute feet positions, not parcel IDs. In particular
//! an ordinary address underneath an old coordinate may be a different building.
use super::*;

pub(crate) fn relocate(p: Pos, tick: u64) -> Pos {
    relocate_live(p, tick, &Changes::new())
}
pub(crate) fn relocate_live(p: Pos, tick: u64, changes: &Changes) -> Pos {
    let in_bounds = |p: Pos| p.x.abs() <= 5000. && p.z.abs() <= 4000.;
    if !in_bounds(p) || !p.y.is_finite() || p.y.abs() > 10000. {
        return spawn();
    }
    // Use the same foot radius, stair slope, deck layer and cabin phase as walk.
    // Merely checking inside/roof would leave people in fixtures or over voids.
    let supported = |q: Pos| {
        in_bounds(q) && contact_live(q, tick, changes).is_some_and(|y| (y - q.y).abs() < 0.001)
    };
    if supported(p) {
        return p;
    }
    // A tick can be saved just after advancing the clock. Keep a passenger
    // whose feet still match the preceding cabin pose on that same cabin.
    if tick > 0
        && contact_live(p, tick - 1, changes).is_some_and(|y| (y - p.y).abs() < 0.001)
        && let Some(y) = contact_live(p, tick, changes)
    {
        return Pos { y, ..p };
    }
    if let Some(h) = nearby(p)
        && h.contains(p, 0.)
    {
        if let Some(q) = stairs::remap(h, p)
            && supported(q)
        {
            return q;
        }
        // Before the B shaft was cut, this was occupied floor. Keep old
        // saves beside that shaft rather than sending them across the plate.
        let f = h.floor(p.y);
        if let Some(r) = h.layout().second
            && !h.on_roof(p)
            && (p.y - h.y(f)).abs() < 0.001
        {
            let (x, z) = h.metric(p);
            let q = h.point(r.0, p.y, r.1 - r.3 / 2. - 0.95);
            if r.encloses(x, z, -0.43) && supported(q) {
                return q;
            }
        }
        // A blocked room on a surviving level can still use its front landing.
        // Don't pick a moving lift or infer an upper floor from a removed tower.
        let (x, z) = if h.modern() {
            let Rect(_, z, _, depth) = h.plate(f);
            (h.layout().entry, z - depth * 0.5 + 2.)
        } else {
            (0., -7.)
        };
        let lobby = h.point(x, h.y(f), z);
        if (p.y - lobby.y).abs() < 0.3 && supported(lobby) {
            return lobby;
        }
    }
    // Prefer the old street position, then search outward, including beyond
    // the widest new landmark. Require both exterior clearance and foot support.
    let street = |x, z| {
        let mut q = Pos::new(x, 0., z);
        if !in_bounds(q) {
            return None;
        }
        q.y = drive_height(x, z, p.y);
        (!solid(q) && supported(q)).then_some(q)
    };
    if let Some(q) = street(p.x, p.z) {
        return q;
    }
    for radius in 1..=48 {
        let d = 2. * radius as f32;
        for (dx, dz) in [
            (d, 0.),
            (-d, 0.),
            (0., d),
            (0., -d),
            (d, d),
            (-d, d),
            (d, -d),
            (-d, -d),
        ] {
            if let Some(q) = street(p.x + dx, p.z + dz) {
                return q;
            }
        }
    }
    spawn()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn displaced_room_and_moving_cabin_use_current_plan() {
        let h = plan::sites()
            .iter()
            .copied()
            .find(|h| h.landmark() == Some(Landmark::Hotel))
            .unwrap();
        let tick = STOP + 10;
        let layout = h.layout();
        let lift = layout.lift.unwrap();
        let passenger = h.point(lift.0, h.cabin(tick - 1).0, lift.1);
        let carried = relocate(passenger, tick);
        assert_eq!(carried, h.point(lift.0, h.cabin(tick).0, lift.1));
        assert_eq!(relocate(carried, tick), carried);
        // The old room now opens onto an empty shaft, two floors up.
        let blocked = h.point(lift.0, h.y(2), lift.1);
        let landing = relocate(blocked, tick);
        assert_ne!(landing, blocked);
        assert_eq!(landing.y, h.y(2));
        assert_eq!(contact(landing, tick), Some(landing.y));
        assert_eq!(relocate(landing, tick), landing);
    }
}
