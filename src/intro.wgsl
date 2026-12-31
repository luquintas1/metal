// The opening: the dot of the logo, big, is a planet of metal. It gets as hot as iron from the furnace, melts,
// runs to both sides and cools down as the letters. What is left of it is the dot. All of it is one liquid: how
// far a pixel is from its edge gives how high it is there, like in `charts.wgsl`. `letters.wgsl` goes before.
//
//   0: seconds since it began   1: how much of it is seen, 0..1   4..7: the color of the metal

const ROOM: f32 = 12.6; // How much fits from side to side
const MIDDLE: vec2<f32> = vec2<f32>(3.62, 0.62);
const BIG: f32 = 1.3; // The planet
const FIRE: vec3<f32> = vec3<f32>(1.0, 0.2, 0.025);

fn ease(from: f32, to: f32, t: f32) -> f32 {
    return smoothstep(from, to, t);
}

// Comes a bit too far, and then back
fn spring(from: f32, long: f32, t: f32) -> f32 {
    let k = clamp((t - from) / long, 0.0, 1.0) - 1.0;
    return 1.0 + 2.4 * k * k * k + 1.4 * k * k;
}

// Two liquids that touch become one
fn join(a: f32, b: f32, soft: f32) -> f32 {
    let h = max(soft - abs(a - b), 0.0) / soft;
    return min(a, b) - h * h * soft * 0.25;
}

// How much of a letter is there: first the ones in the middle, where the metal falls
fn poured(x: f32, t: f32) -> f32 {
    return ease(0.0, 0.7, t - 1.6 - abs(x - MIDDLE.x) * 0.05);
}

// 1 is cold. From the left to the right
fn cold(x: f32, t: f32) -> f32 {
    return ease(0.0, 0.6, t - 2.35 - x * 0.055);
}

// How thick the liquid is that has not become letters yet
fn thick(t: f32) -> f32 {
    return BIG * spring(0.0, 0.6, t) * mix(1.0, 0.32, ease(1.2, 1.95, t)) - 0.8 * ease(1.95, 2.7, t);
}

fn liquid(at: vec2<f32>, t: f32) -> f32 {
    let hot = ease(0.75, 1.4, t) * (1.0 - cold(at.x, t));
    // It never stays still
    let p = at + hot * vec2<f32>(0.07 * sin(at.y * 3.1 + t * 5.0) + 0.04 * sin(at.y * 6.3 - t * 7.0), 0.09 * sin(at.x * 2.3 + t * 4.3) + 0.05 * sin(at.x * 4.9 - t * 6.1));
    let wide = 3.35 * ease(1.25, 2.1, t);
    let r = thick(t);
    // It sinks before it runs
    let low = MIDDLE.y - 0.15 * ease(1.1, 1.5, t);
    var d = length(vec2<f32>(max(abs(p.x - MIDDLE.x) - wide, 0.0), p.y - low)) - r;
    // Drops that come loose and fall
    for (var i = 0; i < 5; i++) {
        let k = f32(i);
        let age = t - 1.42 - 0.13 * fract(k * 0.618 + 0.2) * 4.0;
        if (age > 0.0 && age < 0.9) {
            let x = MIDDLE.x + (fract(k * 0.618 + 0.35) - 0.5) * 2.0 * wide;
            let y = low - max(r, 0.1) * 0.7 - 3.4 * age * age;
            d = join(d, length((p - vec2<f32>(x, y)) * vec2<f32>(1.0, 0.8)) - 0.17 * (1.0 - age / 0.9), 0.3);
        }
    }
    let there = poured(p.x, t);
    if (there <= 0.0) { return d; }
    let dot = length(p - DOT.xy) - 0.2;
    return join(d, min(word(p), dot) + 0.5 * (1.0 - there) + 6.0 * pow(1.0 - there, 12.0), 0.02 + 0.55 * (1.0 - there));
}

// Waves that bend the next ones, as how the surface leans, and in z how hot it is there
fn waves(p: vec2<f32>, t: f32) -> vec3<f32> {
    var q = p * 1.5;
    var out = vec2<f32>(0.0);
    var warm = 0.0;
    var high = 0.5;
    for (var i = 0; i < 4; i++) {
        let k = f32(i);
        q += 0.7 * sin(q.yx * 1.3 + vec2<f32>(t * 1.5 + k * 1.9, k * 2.3 - t * 1.2));
        out += high * cos(q + vec2<f32>(t * 0.8, -t * 0.7));
        warm += high * sin(q.x + t) * sin(q.y - t * 0.6);
        q = turn(q, 1.1) * 1.7;
        high *= 0.55;
    }
    return vec3<f32>(out, warm);
}

// Iron, from almost black to almost white
fn glowing(heat: f32) -> vec3<f32> {
    return vec3<f32>(ease(0.05, 0.6, heat), 0.72 * pow(ease(0.25, 1.15, heat), 1.6), 0.45 * pow(ease(0.6, 1.3, heat), 2.0));
}

fn surface(n: vec3<f32>, tint: vec3<f32>, heat: f32, warm: f32) -> vec3<f32> {
    let steel = metal(n, tint);
    // Where it is thicker it is hotter, and a crust floats on it
    let fire = glowing(0.45 + 0.4 * n.z + 0.75 * warm) + steel * 0.22;
    return min(mix(steel, fire, heat), vec3<f32>(1.0));
}

struct Ring {
    d: f32,
    n: vec3<f32>,
    front: bool,
}

// Around a planet, on the plane that looks to `axis`
fn ring(p: vec2<f32>, axis: vec3<f32>, r: f32, wide: f32) -> Ring {
    let q = vec3<f32>(p, -dot(axis.xy, p) / axis.z);
    let far = max(length(q), 0.0001);
    let u = clamp((far - r) / wide, -1.0, 1.0);
    return Ring(abs(far - r) - wide, normalize(q / far * u + axis * sqrt(1.0 - u * u) + vec3<f32>(0.0, 0.0, 0.001)), q.z > 0.0);
}

fn over(front: vec3<f32>, a: f32, back: vec4<f32>) -> vec4<f32> {
    return vec4<f32>(front * a, a) + back * (1.0 - a);
}

@fragment
fn fs_main(in: RuneShaderIn) -> @location(0) vec4<f32> {
    let size = u_rune.pixel_size;
    let one = ROOM / size.x;
    let p = (in.uv - vec2<f32>(0.5)) * size * vec2<f32>(1.0, -1.0) * one + MIDDLE;
    let t = rune_param(0);
    let tint = vec3<f32>(rune_param(4), rune_param(5), rune_param(6));
    let ember = ease(0.6, 1.35, t);
    let heat = ember * (1.0 - cold(p.x, t));

    // The ring of the big one turns, and falls into it. The one of the dot comes when the letters are cold
    let sway = 0.35 * sin(t * 2.2 - 0.6);
    let axis = normalize(vec3<f32>(0.32 + sway * 0.5, 0.85, 0.42 + 0.12 * sin(t * 3.0)));
    let fall = ease(0.95, 1.5, t);
    let grown = spring(0.2, 0.7, t);
    let big = ring(p - MIDDLE, axis, max(2.35 * grown * (1.0 - 0.72 * fall), 0.01), 0.17);
    let last = spring(2.95, 0.5, t);
    let turning = 1.6 * (1.0 - ease(2.95, 3.7, t));
    let little = ring(p - DOT.xy, normalize(vec3<f32>(turn(vec2<f32>(0.75, 0.75), turning), 0.3).xzy), max(0.44 * last, 0.01), 0.07);
    let bigs = clamp(0.5 - big.d / max(fwidth(big.d), one), 0.0, 1.0) * ease(0.2, 0.35, t) * (1.0 - ease(1.3, 1.5, t));
    let littles = clamp(0.5 - little.d / max(fwidth(little.d), one), 0.0, 1.0) * ease(2.95, 3.1, t);

    let d = liquid(p, t);
    let e = 0.012;
    let g = vec2<f32>(liquid(p + vec2<f32>(e, 0.0), t) - liquid(p - vec2<f32>(e, 0.0), t), liquid(p + vec2<f32>(0.0, e), t) - liquid(p - vec2<f32>(0.0, e), t)) / (2.0 * e);

    // Its light on what is around, that becomes a shadow: the logo is read over any wallpaper
    let near = max(d, 0.0);
    var out = over(mix(vec3<f32>(0.0), FIRE, heat), mix(0.42 * exp(-near / 0.22), 0.5 * exp(-near / 0.42) + 0.16 * exp(-near / 1.1), heat) * ease(0.0, 0.3, t), vec4<f32>(0.0));

    let wave = waves(p, t);
    let burnt = ember * (1.0 - cold(DOT.x, t));
    if (!big.front) { out = over(surface(big.n, tint, ember, wave.z), bigs, out); }
    if (!little.front) { out = over(surface(little.n, tint, burnt, wave.z), littles, out); }

    // Round like a ball while it is one, and like a tube where it is a letter
    let round = mix(max(thick(t), WIDE * 1.15), WIDE * 1.15, poured(p.x, t));
    let steep = 1.0 - clamp(-d / round, 0.0, 1.0);
    var lean = g / max(length(g), 1.0) * steep * 0.96 + wave.xy * mix(0.05, 0.22, heat);
    lean *= min(1.0, 0.97 / max(length(lean), 0.001));
    let n = normalize(vec3<f32>(lean, sqrt(1.0 - dot(lean, lean))));
    // A light that crosses the letters when they are cold
    let sheen = 0.55 * exp(-pow((p.x + 0.7 * p.y - (t - 3.0) * 11.0) / 0.55, 2.0));
    let body = min(surface(n, mix(tint, vec3<f32>(1.0), 0.3), heat, wave.z) + sheen, vec3<f32>(1.0));
    out = over(body, clamp(0.5 - d / (one * max(length(g), 0.6)), 0.0, 1.0) * ease(0.0, 0.08, t), out);

    if (big.front) { out = over(surface(big.n, tint, ember, wave.z), bigs, out); }
    if (little.front) { out = over(surface(little.n, tint, burnt, wave.z), littles, out); }

    // Nothing is cut at the end of the window
    let edge = min(in.uv, vec2<f32>(1.0) - in.uv);
    out *= rune_param(1) * ease(0.0, 0.08, edge.x) * ease(0.0, 0.1, edge.y);
    if (out.a <= 0.002) { return vec4<f32>(0.0); }
    return rune_from_srgb(vec4<f32>(rune_linear_to_srgb(out.rgb / out.a), out.a));
}
