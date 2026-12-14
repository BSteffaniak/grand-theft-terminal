//! Public walks between historic courtyards and the station roads. The
//! road survey diverts around cuttings; the old doors still face the rail.

fn strip(x: f32, z: f32, a: f32, b: f32, c: f32, d: f32) -> bool {
    (x - x.clamp(a.min(c), a.max(c))).hypot(z - z.clamp(b.min(d), b.max(d))) <= 1.85
}

pub(super) fn path(x: f32, z: f32) -> bool {
    if (-32.0..=95.).contains(&z) {
        // Mid-block walks between rows. Skirt the courtyard seat wall.
        if x.abs() < 65. && (strip(x, z, -59., 39., -7., 39.) || strip(x, z, 7., 38., 59., 38.)) {
            return true;
        }
        if (-489.0..=601.).contains(&x)
            && (strip(x, z, -481., 13., -7., 13.)
                || strip(x, z, 563., 13., 589., 13.)
                || strip(x, z, 565., 13., 565., 90.))
        {
            return true;
        }
        // Station approaches on the outer lines use the level ends of
        // the excavation, not the unsupported surface of the open cut.
        for station in [-4320., -2400., 2400.] {
            let u = x - station;
            if strip(u, z, 17.5, 13., 24., 13.) || strip(u, z, 17.5, 13., 17.5, -26.) {
                return true;
            }
        }
    }
    // East terminal: turn around the end, clear of both platform and track.
    if (x - 1944.).abs() < 32.
        && (strip(x, z, 1944., -946., 1944., -979.) || strip(x, z, 1944., -979., 1920., -979.))
    {
        return true;
    }
    false
}
