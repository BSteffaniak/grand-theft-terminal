// GTT's look, as `paint_modern`'s closure draws it: night shadows, water and wet streets, haze,
// sky and clouds, rain. Colours are packed as in Rust (0xRRGGBB) and mixed with the same
// truncation. `twin.rs` lays the data out.

const $TAU = 6.283185307179586;

fn $packed(color: vec3<f32>) -> u32 {
    let c = vec3<u32>(color);
    return (c.r << 16u) | (c.g << 8u) | c.b;
}

fn $color(at: u32, part: u32) -> u32 {
    return u32($data(at)[part]);
}

fn $channel(a: u32, b: u32, t: f32, shift: u32) -> u32 {
    let x = f32((a >> shift) & 255u);
    let y = f32((b >> shift) & 255u);
    return u32(max(x + (y - x) * t, 0.0)) << shift;
}

fn $mix(a: u32, b: u32, t: f32) -> u32 {
    return $channel(a, b, t, 16u) | $channel(a, b, t, 8u) | $channel(a, b, t, 0u);
}

fn $smooth(value: f32) -> f32 {
    let t = clamp(value, 0.0, 1.0);
    return t * t * (3.0 - 2.0 * t);
}

// `sin` is only promised to be good near zero.
fn $sin(angle: f32) -> f32 {
    return sin(angle - $TAU * floor(angle / $TAU + 0.5));
}

fn $corner(at: vec2<i32>) -> f32 {
    let cell = bitcast<vec2<u32>>(at);
    let n = (cell.x * 0x9e3779b9u) ^ (cell.y * 0x85ebca6bu);
    return f32(((n ^ (n >> 16u)) * 0x7feb352du) >> 16u) / 65535.0;
}

fn $noise(at: vec2<f32>) -> f32 {
    let cell = vec2<i32>(floor(at));
    let u = $smooth(at.x - f32(cell.x));
    let v = $smooth(at.y - f32(cell.y));
    let near = $corner(cell) * (1.0 - u) + $corner(cell + vec2<i32>(1, 0)) * u;
    let far = $corner(cell + vec2<i32>(0, 1)) * (1.0 - u) + $corner(cell + vec2<i32>(1, 1)) * u;
    return near * (1.0 - v) + far * v;
}

// `ray` of length 1, here and in `$sky`.
fn $skyline(ray: vec3<f32>) -> u32 {
    let strength = $data(4u).z;
    let horizon = $color(0u, 1u);
    if strength == 0.0 {
        return horizon;
    }
    let toward = $smooth(0.5 + 0.5 * dot(ray, $data(2u).xyz));
    return $mix(horizon, $color(1u, 1u), strength * toward);
}

fn $sky(ray: vec3<f32>) -> u32 {
    let h = ray.y;
    let horizon = $skyline(ray);
    if h <= 0.0 {
        return horizon;
    }
    let twilight = $data(1u).z;
    let overcast = $data(1u).w;
    let sun = $data(2u);
    let clouds = $data(3u);
    let direct = sun.w;
    let facing = clamp(dot(ray, sun.xyz), 0.0, 1.0);
    // Powers 10 and 110, multiplied out: `pow` is less exact.
    let p2 = facing * facing;
    let p4 = p2 * p2;
    let p8 = p4 * p4;
    let p10 = p8 * p2;
    let p20 = p10 * p10;
    let p40 = p20 * p20;
    let p110 = p40 * p40 * p20 * p10;
    let glow = p10 * direct;
    let elevation = $smooth(sqrt(h * 1.33));
    var sky = $mix(horizon, $color(0u, 0u), elevation);
    sky = $mix(sky, 0xffbd75u, glow * (0.16 + 0.59 * twilight));
    sky = $mix(sky, 0xffebadu, p110 * direct * 0.8);
    sky = $mix(sky, 0xfffef0u, $smooth((facing - 0.9986) * 1200.0) * direct);

    let scale = 2.5 / (h + 0.20);
    let x = ray.x * scale - clouds.x;
    let z = ray.z * scale + clouds.y;
    let bank = $noise(vec2<f32>(x, z));
    let detail = $noise(vec2<f32>(2.1 * x - 1.3 * z, 1.3 * x + 2.1 * z));
    let field = 0.67 * bank + 0.23 * detail + 0.10 * $noise(vec2<f32>(5.1 * x, 6.2 * z));
    let density = field + 0.48 * clouds.z - 0.63;
    let cover = $smooth((density + 0.08) * 5.5) * $smooth(h * 11.0);
    let core = $smooth((density + 0.02) * 3.3);
    let body = $mix($color(0u, 2u), $color(0u, 3u), core * (0.95 - 0.40 * detail));
    let rim = $mix(body, 0xfff4cbu, glow * (1.0 - core) * 0.94);
    let deck = $mix(sky, rim, cover * (0.89 - 0.28 * overcast));
    return $mix(deck, horizon, clouds.w * 0.75);
}

fn $marine(from_y: f32, to_y: f32) -> f32 {
    let scales = 1.0 + max(vec2<f32>(from_y, to_y), vec2<f32>(0.0)) / 120.0;
    return 0.24 + 0.76 / (scales.x * scales.y);
}

fn $haze(color: u32, depth: f32, ray: vec3<f32>) -> u32 {
    let stretch = length(ray);
    let d = depth * stretch - 12.0;
    if d <= 0.0 {
        return color;
    }
    let rain = $data(4u).x;
    let visibility = $data(4u).y;
    let fog = $data(3u).w;
    let low = d * $marine(eye().y, eye().y + depth * ray.y);
    let near = min(0.39 + 0.32 * rain + 0.58 * fog, 0.92) * low / (low + 108.0 - 73.0 * fog);
    let path = 0.55 * d + 0.45 * low;
    let far = (0.84 + 0.14 * fog) * path / (path + visibility);
    return $mix($mix(color, $color(1u, 0u), near), $skyline(ray / stretch), far);
}

fn $night(color: u32, amount: f32, depth: f32, ray_y: f32) -> u32 {
    let peak = max(max(color >> 16u, (color >> 8u) & 255u), color & 255u);
    if peak >= 96u {
        return color;
    }
    let low = $smooth((-ray_y * depth - 0.5) / 0.8);
    let near = $smooth((12.0 - depth) / 10.0);
    let lift = min(f32(peak) * 0.5, 12.0) * $smooth(f32(96u - peak) / 64.0)
        * (1.0 + 0.75 * low * near);
    return color + 0x010101u * u32(lift * amount + 0.5);
}

// Whether `at`, an offset from the eye, is on open water. Its draws have a tag of their own; the
// height only tells their top from their sides.
fn $open_water(at: vec3<f32>, tag: u32) -> bool {
    if tag != 2u {
        return false;
    }
    let start = u32($data(7u).z);
    for (var i = 0u; i < u32($data(8u).x); i++) {
        let middle = $data(start + 2u * i);
        let size = $data(start + 2u * i + 1u);
        if abs(at.y - middle.y) < 0.01 + 0.001 * min(abs(at.y), 30.0)
            && abs(at.x - middle.x) <= size.x && abs(at.z - middle.z) <= size.z {
            return true;
        }
    }
    return false;
}

fn $wetness(at: vec3<f32>) -> f32 {
    let start = u32($data(7u).w);
    var amount = 0.0;
    for (var i = 0u; i < u32($data(8u).y); i++) {
        let pool = $data(start + i);
        let to = at - pool.xyz;
        let d2 = to.x * to.x + to.z * to.z;
        if d2 < 32.0 && abs(to.y) < 0.32 {
            amount = max(amount, pool.w * $smooth(1.0 - d2 / 32.0));
        }
    }
    return amount;
}

fn $streaks(color: u32, at: vec3<f32>, normal: vec3<f32>, wet: f32, wave: f32) -> u32 {
    var result = color;
    let start = u32($data(9u).z);
    for (var i = 0u; i < u32($data(8u).z); i++) {
        let light = $data(start + 2u * i);
        let to = light.xyz - at;
        let along = to.x * normal.x + to.z * normal.z;
        let r = length(to);
        if to.y <= 0.0 || along <= 0.0 || r >= light.w {
            continue;
        }
        let side = abs(to.x * normal.z - to.z * normal.x);
        let streak = $smooth(1.0 - side / (0.36 + 0.10 * r));
        if streak == 0.0 {
            continue;
        }
        let more = $data(start + 2u * i + 1u);
        let power = more.y * (1.0 - r / light.w);
        result = $mix(result, u32(more.x), wet * power * streak * (1.05 + 0.63 * wave));
    }
    return result;
}

fn $reflections(color: u32, pixel: Pixel) -> u32 {
    let ray = pixel.ray;
    let depth = pixel.depth;
    if ray.y >= 0.0 || ($data(8u).x == 0.0 && depth > 36.0) {
        return color;
    }
    let at = ray * depth;
    let water = $open_water(at, pixel.tag);
    var wet = 1.0;
    if !water {
        if depth > 36.0 || pixel.tag != 1u {
            return color;
        }
        wet = $wetness(at);
        if wet <= 0.0 {
            return color;
        }
    }
    // What the eye's own place adds to the angles, for water and for streets. Model z is -z.
    let bases = select($data(6u).zw, $data(6u).xy, water);
    let inner = $sin(at.x * 2.7 + at.z * 1.4 + bases.y);
    let ripple = $sin(at.x * 0.67 - at.z * 3.1 + bases.x + inner);
    let wave = ripple * (0.16 + 0.84 * $smooth(1.0 - depth / 55.0));
    let normal = ray / length(ray);
    let reflected = vec3<f32>(normal.x, wave * 0.023 - normal.y, normal.z);
    let grazing = 1.0 + normal.y;
    var mirror = 0u;
    var hit = false;
    var reaches = array<f32, 5>(4.0, 14.0, 50.0, 220.0, 1800.0);
    for (var i = 0u; i < 5u; i++) {
        let probe = seen(at + reflected * reaches[i]);
        if probe.z < $data(5u).y || probe.x < 0.0 || probe.y < 0.0 {
            break;
        }
        if any(probe.xy >= vec2<f32>(view_size())) {
            continue;
        }
        let there = vec2<u32>(probe.xy);
        let found = scene_depth(there);
        if found > depth + 0.1 && found <= probe.z {
            mirror = $packed(scene_color(there));
            hit = true;
            break;
        }
    }
    if !hit {
        mirror = $sky(normalize(reflected));
    }
    if water {
        return $mix(color, mirror, (0.18 + 0.58 * grazing * grazing) * (0.90 + 0.10 * wave));
    }
    let result = $mix(color, mirror, wet * (0.18 + 0.24 * grazing + 0.12 * wave));
    return $streaks(result, at, normal, wet, wave);
}

// Whether a drop falls through the cell `x`, `row`, whose middle is `depth` away.
fn $falls(x: u32, row: u32, depth: f32) -> bool {
    let ticks = u32($data(7u).x) + (u32($data(7u).y) << 16u);
    let drift = i32($data(u32($data(9u).w) + row / 4u)[row % 4u]);
    let across = x - bitcast<u32>(drift);
    let seed = (across * 0x9e3779b9u) ^ ((row - ticks) * 0x85ebca6bu);
    let chance = ((seed ^ (seed >> 16u)) * 0x7feb352du) >> 24u;
    return chance < u32($data(5u).z) && (depth == 0.0 || depth > 1.0);
}

fn $rain(color: u32, at: vec2<u32>, scale: u32) -> u32 {
    let step = at.y % (2u * scale);
    let left = min(scale / 2u + 1u - step / 4u, scale - 1u);
    let offset = select(left, scale - 1u - left, $data(9u).x > 0.0);
    let cell = vec2<u32>(at.x / scale, at.y / (2u * scale));
    if at.x % scale != offset || cell.y >= u32($data(8u).w) {
        return color;
    }
    let middle = vec2<u32>(cell.x, 2u * cell.y) * scale + scale / 2u;
    if !$falls(cell.x, cell.y, scene_depth(middle)) {
        return color;
    }
    let alpha = select(0.33, 0.56, step >= scale);
    return $mix(color, 0xbcd6f2u, alpha * (1.0 - 0.45 * $data(9u).y));
}

fn $shade(pixel: Pixel) -> vec3<f32> {
    var color = 0u;
    if pixel.depth > 0.0 {
        color = $packed(pixel.color);
        let night = $data(4u).w;
        if night >= 0.0 {
            color = $night(color, night, pixel.depth, pixel.ray.y);
        }
        if $data(8u).x + $data(8u).y > 0.0 {
            color = $reflections(color, pixel);
        }
        color = $haze(color, pixel.depth, pixel.ray);
    } else {
        color = $sky(normalize(pixel.ray));
    }
    let scale = view_size().x / u32($data(5u).x);
    if scale > 1u && $data(5u).w > 0.0 {
        color = $rain(color, pixel.at, scale);
    }
    return vec3<f32>(vec3<u32>(color >> 16u, color >> 8u, color) & vec3<u32>(255u));
}
