// The bunny, in 3D and of liquid metal: round shapes melted together. Each pixel looks for them
// along a ray, and shows the light that comes from where the metal reflects it.
// It looks at +x, up is +y and +z comes to whoever looks. The floor is y = 0, and it is about
// 1.6 tall with the ears.
//
//   0: where it is, 0..1 of the width   1: turn, 0 looks right and pi left   2: height   3: pitch
//   4: stretch, -1..1                   5: ears, 0 up and 1 back             6: eyes, 1 closed
//   7: lying down, 0..1                 8: breath, -1..1                     9: head turn
//  10: the z's of its sleep, 0 none, then 1..2 and again
//  11: how much the metal has flowed   12..15: its color
//  16: size, 1 for an adult            17: dirt, 0..1
//  18: what it thinks of: 0 nothing, 1 food, 2 a bath, 3 medicine, 4 to play, 5 to sleep
//  19: the hearts of its joy, 0 none, then 1..2

const VIEW: f32 = 1.86; // What fits in the height of the element
const TILT: f32 = 0.2; // Seen a little from above

const SILVER: vec3<f32> = vec3<f32>(0.93, 0.94, 0.97);
const DARK: vec3<f32> = vec3<f32>(0.004, 0.004, 0.006);

fn turn(p: vec2<f32>, a: f32) -> vec2<f32> {
    let c = cos(a);
    let s = sin(a);
    return vec2<f32>(c * p.x + s * p.y, c * p.y - s * p.x);
}

fn egg(p: vec3<f32>, r: vec3<f32>) -> f32 {
    let k = length(p / r);
    return k * (k - 1.0) / max(length(p / (r * r)), 0.0001);
}

fn melt(a: f32, b: f32, k: f32) -> f32 {
    let h = max(k - abs(a - b), 0.0) / k;
    return min(a, b) - h * h * k * 0.25;
}

// From the world to the body
fn body(world: vec3<f32>) -> vec3<f32> {
    var p = world;
    p.y -= rune_param(2);
    let t = turn(p.xz, rune_param(1));
    p = vec3<f32>(t.x, p.y, t.y);
    let q = turn(p.xy - vec2<f32>(0.0, 0.35), rune_param(3)) + vec2<f32>(0.0, 0.35);
    return vec3<f32>(q, p.z);
}

// From the body to the head, with the neck at zero
fn head(p: vec3<f32>) -> vec3<f32> {
    let lie = rune_param(7);
    var h = p - vec3<f32>(0.34 + 0.06 * rune_param(4), 0.72 - 0.34 * lie + 0.012 * rune_param(8), 0.0);
    let t = turn(h.xz, rune_param(9));
    h = vec3<f32>(t.x, h.y, t.y);
    let n = turn(h.xy, -0.16 * lie);
    return vec3<f32>(n, h.z);
}

// From the head to the ear of its side, along y
fn ear(h: vec3<f32>) -> vec3<f32> {
    var e = vec3<f32>(h.x + 0.07, h.y - 0.2, abs(h.z) - 0.11);
    let back = turn(e.xy, 0.12 + 1.35 * rune_param(5));
    let out = turn(vec2<f32>(e.z, back.y), 0.2 - 0.1 * rune_param(5));
    return vec3<f32>(back.x, out.y, out.x);
}

const EYE: vec3<f32> = vec3<f32>(0.185, 0.05, 0.2);

fn tail() -> vec3<f32> {
    return vec3<f32>(-0.62 - 0.2 * max(rune_param(4), 0.0), 0.4 - 0.08 * rune_param(7), 0.0);
}

// How far, and of what: 0 the metal, 2 eye
fn scene(world: vec3<f32>) -> vec2<f32> {
    let p = body(world);
    let long = rune_param(4);
    let lie = rune_param(7);
    let puff = 1.0 + 0.025 * rune_param(8);
    let side = vec3<f32>(p.xy, abs(p.z));

    var d = egg(p - vec3<f32>(-0.24 - 0.09 * long, 0.37 - 0.07 * lie, 0.0), vec3<f32>(0.37 + 0.05 * long, 0.36 - 0.05 * lie - 0.04 * long, 0.33) * puff);
    d = melt(d, egg(p - vec3<f32>(0.13 + 0.07 * long, 0.36 - 0.1 * lie, 0.0), vec3<f32>(0.28, 0.27 - 0.03 * lie, 0.25) * puff), 0.22);
    // Thighs, then feet that push back and arms that reach out when it stretches
    d = melt(d, egg(side - vec3<f32>(-0.25 - 0.1 * long, 0.25, 0.2), vec3<f32>(0.24, 0.22, 0.14)), 0.08);
    let flat = 1.0 - 0.5 * lie;
    d = melt(d, egg(side - vec3<f32>(-0.13 - 0.34 * long, 0.07, 0.21), vec3<f32>(0.23, 0.075 * flat, 0.09)), 0.06);
    d = melt(d, egg(side - vec3<f32>(0.27 + 0.2 * long, 0.13 - 0.06 * lie, 0.12), vec3<f32>(0.09 + 0.05 * abs(long), 0.14 - 0.06 * lie, 0.075)), 0.1);

    let h = head(p);
    d = melt(d, egg(h, vec3<f32>(0.29, 0.265, 0.265)), 0.09);
    d = melt(d, egg(vec3<f32>(h.x - 0.19, h.y + 0.09, abs(h.z) - 0.06), vec3<f32>(0.13, 0.105, 0.115)), 0.1);
    let e = ear(h);
    d = melt(d, egg(e - vec3<f32>(0.0, 0.3, 0.0), vec3<f32>(0.075, 0.36, 0.115)), 0.06);

    // The tail is a drop that almost falls off when it stretches
    d = melt(d, length(p - tail()) - 0.135, 0.07);
    d = melt(d, egg(h - vec3<f32>(0.325, -0.045, 0.0), vec3<f32>(0.03, 0.026, 0.038)), 0.02);
    // The surface is never quite still while it flows
    let flow = rune_param(11);
    d += 0.009 * sin(p.x * 9.0 + flow * 3.1) * sin(p.y * 8.0 - flow * 2.3) * sin(p.z * 9.0 + flow * 1.7);

    var out = vec2<f32>(d, 0.0);
    // Closed eyes are only painted
    let open = 1.0 - rune_param(6);
    if (open > 0.3) {
        let eye = egg(vec3<f32>(h.xy, abs(h.z)) - EYE, vec3<f32>(0.06, 0.078 * open, 0.05));
        if (eye < out.x) { out = vec2<f32>(eye, 2.0); }
    }
    return out;
}

fn normal(p: vec3<f32>) -> vec3<f32> {
    // In a loop, so the compiler gets one copy of the scene and not four
    var n = vec3<f32>(0.0);
    for (var i = 0u; i < 4u; i++) {
        let e = vec3<f32>(vec3<u32>(((i + 3u) >> 1u) & 1u, (i >> 1u) & 1u, i & 1u) * 2u) * 0.5773 - 0.5773;
        n += e * scene(p + e * 0.004).x;
    }
    return normalize(n);
}

// What the metal is tinted with, in light and not in sRGB: the accent, and silver where a bunny is
// white or pink. The last number is 1 on the lines of closed eyes
fn paint(world: vec3<f32>) -> vec4<f32> {
    let p = body(world);
    let h = head(p);
    let muzzle = 1.0 - smoothstep(0.0, 0.05, egg(vec3<f32>(h.x - 0.27, h.y + 0.12, h.z), vec3<f32>(0.15, 0.105, 0.17)));
    let end = 1.0 - smoothstep(0.14, 0.2, length(p - tail()));
    // Inside the ears: their front and their outside, so it is also seen from the side
    let e = ear(h);
    let inner = 1.0 - smoothstep(0.75, 1.0, length(vec2<f32>((e.y - 0.31) / 0.27, (e.z - 0.02) / 0.075)));
    let front = inner * smoothstep(-0.01, 0.02, e.x) * step(e.x, 0.12);
    let flank = (1.0 - smoothstep(0.7, 1.0, length(vec2<f32>((e.y - 0.31) / 0.25, (e.x - 0.012) / 0.042)))) * smoothstep(0.02, 0.05, e.z) * step(e.z, 0.2);
    let silver = max(max(muzzle, end), max(front, flank) * step(0.06, e.y));
    // A small smile for each closed eye
    let u = dot(vec2<f32>(h.x, abs(h.z)) - EYE.xz, vec2<f32>(0.73, -0.68));
    let lid = abs(h.y - EYE.y + 0.03 - 9.0 * u * u);
    let closed = (1.0 - smoothstep(0.014, 0.026, lid)) * step(abs(u), 0.085) * step(0.7, rune_param(6));
    let accent = vec3<f32>(rune_param(12), rune_param(13), rune_param(14));
    return vec4<f32>(mix(accent, SILVER, silver), closed);
}

// Dry mud, in patches. More of them the dirtier it is
fn mud(world: vec3<f32>) -> f32 {
    let dirt = rune_param(17);
    if (dirt <= 0.0) { return 0.0; }
    let p = body(world);
    let n = sin(p.x * 7.3 + 0.9) * sin(p.y * 8.1 + 2.2) * sin(p.z * 6.7 + 0.8) + 0.35 * sin(p.x * 17.0 + 3.0 * p.y) * sin(p.y * 19.0 + p.z * 9.0);
    return smoothstep(0.0, 0.08, n - 0.62 + 0.52 * dirt);
}

// The studio of Rune's liquid metal, so it matches the other pieces: a sky that is lightest just
// above a hard horizon, a soft box overhead and a strip light on each side, over a dark floor.
// The floor is lighter here: this one is small, and the bar behind it is black
fn studio(r: vec3<f32>) -> vec3<f32> {
    let e = r.y + 0.1;
    let sky = 0.26 + 0.6 * exp(-max(e, 0.0) * 3.2) + 0.4 * exp(-max(e, 0.0) * 24.0);
    let above = smoothstep(0.78, 0.95, dot(r, normalize(vec3<f32>(-0.3, 0.82, 0.5)))) * 2.2;
    let right = exp(-pow((r.x - 0.6) / 0.1, 2.0)) * smoothstep(-0.05, 0.2, e) * 1.5;
    let left = exp(-pow((r.x + 0.72) / 0.08, 2.0)) * smoothstep(0.0, 0.25, e) * 0.8;
    let far = smoothstep(0.05, 1.0, -e);
    let ground = 0.1 + 0.36 * far * far + 0.16 * exp(-pow((r.x + 0.25) / 0.35, 2.0)) * smoothstep(0.25, 0.9, -e);
    return mix(ground * vec3<f32>(1.04, 1.0, 0.95), (sky + above + right + left) * vec3<f32>(0.97, 0.99, 1.03), smoothstep(-0.03, 0.03, e));
}

// Ripples that run over it
fn ripple(p: vec3<f32>) -> vec3<f32> {
    let t = rune_param(11);
    let q = p * 6.5;
    return vec3<f32>(sin(q.y + 1.4 * sin(q.z * 0.8 + t * 1.3) + t), sin(q.x * 1.1 + 1.6 * sin(q.y * 0.7 - t) - t * 0.8), sin(q.x + 1.2 * sin(q.y + t * 0.9)));
}

// In light and not in sRGB, so the rays of a pixel can be added
fn shade(at: vec2<f32>) -> vec4<f32> {
    let dir = vec3<f32>(0.0, -sin(TILT), -cos(TILT));
    let up = vec3<f32>(0.0, cos(TILT), -sin(TILT));
    let from = vec3<f32>(at.x, 0.0, 0.0) + up * at.y - dir * 3.0;
    var t = 1.7;
    for (var i = 0; i < 48; i++) {
        let p = from + dir * t;
        let hit = scene(p);
        if (hit.x < 0.003) {
            let smooth_n = normal(p);
            if (hit.y > 1.5) {
                // Black glass, with a spark that is always towards the light
                let spark = smoothstep(0.86, 0.93, dot(smooth_n, normalize(vec3<f32>(-0.1, 0.62, 0.75)))) * (1.0 - rune_param(6));
                return vec4<f32>(DARK + spark, 1.0);
            }
            let n = normalize(smooth_n + 0.13 * ripple(body(p)));
            let r = reflect(dir, n);
            let tint = paint(p);
            let facing = clamp(1.0 + dot(n, dir), 0.0, 1.0);
            // The color where it is seen from the front, white at the edges, and a little of a rainbow
            var f = tint.rgb + (1.0 - tint.rgb) * pow(facing, 5.0);
            f *= mix(vec3<f32>(1.0), 0.6 + 0.8 * (0.5 + 0.5 * cos(6.283 * (1.6 * facing + vec3<f32>(0.0, 0.33, 0.67)))), 0.25 * smoothstep(0.05, 0.5, facing));
            // Darker between the legs and near the floor
            let open = clamp(scene(p + smooth_n * 0.12).x / 0.12, 0.0, 1.0);
            let c = f * studio(vec3<f32>(r.x, dot(r, up), -dot(r, dir))) * mix(0.55, 1.0, open);
            let soft = select(c, 0.78 + 0.22 * (1.0 - exp((0.78 - c) / 0.22)), c > vec3<f32>(0.78));
            let earth = vec3<f32>(0.13, 0.066, 0.03) * (0.45 + 0.75 * max(smooth_n.y, 0.0) + 0.25 * max(smooth_n.z, 0.0));
            return vec4<f32>(mix(mix(soft, earth, 0.9 * mud(p)), DARK, tint.a), 1.0);
        }
        t += hit.x * 0.85;
        if (t > 4.4) { break; }
    }
    return vec4<f32>(0.0);
}

fn stroke(p: vec2<f32>, a: vec2<f32>, b: vec2<f32>) -> f32 {
    let q = p - a;
    let v = b - a;
    return length(q - v * clamp(dot(q, v) / dot(v, v), 0.0, 1.0));
}

// Three z's that rise from the head, one after the other
fn dream(at: vec2<f32>) -> f32 {
    let time = rune_param(10);
    if (time < 1.0) { return 0.0; }
    let ahead = cos(rune_param(1));
    let size = rune_param(16);
    var out = 0.0;
    for (var i = 0; i < 3; i++) {
        let k = fract(time + f32(i) / 3.0);
        let s = 0.07 + 0.07 * k;
        let p = (at - vec2<f32>(ahead * (0.42 * size + 0.3 * k) + 0.05 * sin(k * 9.0), 0.78 * size + 0.75 * k)) / s;
        let d = min(min(stroke(p, vec2<f32>(-1.0, 1.0), vec2<f32>(1.0, 1.0)), stroke(p, vec2<f32>(1.0, 1.0), vec2<f32>(-1.0, -1.0))), stroke(p, vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, -1.0)));
        out = max(out, (1.0 - smoothstep(0.2, 0.55, d)) * smoothstep(0.0, 0.2, k) * (1.0 - smoothstep(0.7, 1.0, k)));
    }
    return out * 0.8;
}

// Below 0 inside of a heart that is about 1 tall
fn heart(at: vec2<f32>) -> f32 {
    let p = vec2<f32>(abs(at.x), at.y + 0.5);
    if (p.y + p.x > 1.0) { return length(p - vec2<f32>(0.25, 0.75)) - 0.353553; }
    let a = p - vec2<f32>(0.0, 1.0);
    let b = p - 0.5 * max(p.x + p.y, 0.0);
    return sqrt(min(dot(a, a), dot(b, b))) * sign(p.x - p.y);
}

fn box(p: vec2<f32>, half: vec2<f32>) -> f32 {
    let q = abs(p) - half;
    return length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0);
}

// Paints over it what is inside of `d`. `soft` is a pixel
fn over(under: vec4<f32>, color: vec3<f32>, d: f32, soft: f32) -> vec4<f32> {
    let a = 1.0 - smoothstep(-0.5 * soft, 0.5 * soft, d);
    return vec4<f32>(color, 1.0) * a + under * (1.0 - a);
}

// The hearts, or a balloon with what it needs. Multiplied by its alpha
fn thought(at: vec2<f32>, one: f32) -> vec4<f32> {
    let size = rune_param(16);
    var out = vec4<f32>(0.0);
    if (rune_param(19) >= 1.0) {
        for (var i = 0; i < 3; i++) {
            let k = clamp((rune_param(19) - 1.0) * 1.5 - 0.2 * f32(i), 0.0, 1.0);
            if (k <= 0.0 || k >= 1.0) { continue; }
            let side = f32((i + 1) % 3) - 1.0;
            let s = 0.36 * smoothstep(0.0, 0.25, k);
            let c = vec2<f32>(side * (0.55 + 0.2 * k), select(0.75, 1.15, i == 0) * size + 0.5 * k);
            let one_heart = over(vec4<f32>(0.0), vec3<f32>(1.0, 0.22, 0.36), heart((at - c) / s), 1.5 * one / s);
            out = one_heart * (1.0 - smoothstep(0.65, 1.0, k)) + out * (1.0 - one_heart.a);
        }
        return out;
    }
    let kind = i32(rune_param(18) + 0.5);
    if (kind == 0) { return out; }
    // Where it looks, or behind when there is no room
    var side = select(-1.0, 1.0, cos(rune_param(1)) > 0.0);
    let edge = (rune_param(0) * u_rune.pixel_size.x + side * 1.5 / one) / u_rune.pixel_size.x;
    if (edge < 0.0 || edge > 1.0) { side = -side; }
    let c = vec2<f32>(side * (0.55 * size + 0.5), 0.6 * size + 0.72);
    let r = 0.4;
    let white = vec3<f32>(0.92, 0.92, 0.9);
    out = over(out, white, length(at - c - vec2<f32>(-side * 0.36, -0.44)) - 0.075, one);
    out = over(out, white, length(at - c) - r, one);
    let p = (at - c) / (r * 0.72);
    let soft = one / (r * 0.72);
    if (kind == 1) {
        let q = turn(p, 0.6);
        let leaf = min(stroke(q, vec2<f32>(0.0, 0.4), vec2<f32>(-0.38, 0.95)), stroke(q, vec2<f32>(0.0, 0.4), vec2<f32>(0.38, 0.95))) - 0.14;
        out = over(out, vec3<f32>(0.05, 0.38, 0.07), leaf, soft);
        let long = clamp((q.y + 1.0) / 1.45, 0.0, 1.0);
        out = over(out, vec3<f32>(1.0, 0.2, 0.01), length(q - vec2<f32>(0.0, -1.0 + 1.35 * long)) - mix(0.1, 0.42, long), soft);
    } else if (kind == 2) {
        let up = clamp((p.y + 0.3) / 1.2, 0.0, 1.0);
        out = over(out, vec3<f32>(0.03, 0.3, 0.95), length(p - vec2<f32>(0.0, -0.3 + 1.2 * up)) - 0.62 * (1.0 - up) - 0.04, soft);
    } else if (kind == 3) {
        out = over(out, vec3<f32>(0.85, 0.02, 0.05), min(box(p, vec2<f32>(0.27, 0.8)), box(p, vec2<f32>(0.8, 0.27))), soft);
    } else if (kind == 4) {
        let ball = length(p) - 0.85;
        out = over(out, vec3<f32>(0.95, 0.42, 0.02), ball, soft);
        out = over(out, vec3<f32>(0.6, 0.02, 0.1), max(ball, abs(length(p - vec2<f32>(-0.9, 0.9)) - 1.2) - 0.17), soft);
    } else {
        out = over(out, vec3<f32>(0.1, 0.08, 0.45), max(length(p) - 0.85, 0.72 - length(p - vec2<f32>(0.45, 0.3))), soft);
    }
    return out;
}

@fragment
fn fs_main(in: RuneShaderIn) -> @location(0) vec4<f32> {
    let one = VIEW / u_rune.pixel_size.y;
    let place = in.uv * u_rune.pixel_size - vec2<f32>(rune_param(0) * u_rune.pixel_size.x, 0.0);
    let from = vec2<f32>(place.x, u_rune.pixel_size.y - place.y) * one - vec2<f32>(0.0, 0.1);
    if (abs(from.x) > 1.55) { return vec4<f32>(0.0); }
    // It grows from the floor
    let size = max(rune_param(16), 0.1);
    let at = from / size;
    var sum = vec4<f32>(0.0);
    if (abs(at.x) < 1.15) {
        // The bar is only 32 pixels tall: each pixel is the average of 9 rays. At home it is larger, and 4 are enough
        let n = select(2, 3, u_rune.pixel_size.y < 80.0);
        for (var i = 0; i < n * n; i++) {
            let part = (vec2<f32>(f32(i % n), f32(i / n)) + 0.5) / f32(n) - 0.5;
            sum += shade(at + part * one / size);
        }
        sum /= f32(n * n);
    }
    let z = dream(from) * (1.0 - sum.a);
    let mind = thought(from, one);
    let all = mind + (sum + vec4<f32>(vec3<f32>(0.6) * z, z)) * (1.0 - mind.a);
    if (all.a <= 0.0) { return vec4<f32>(0.0); }
    return rune_from_srgb(vec4<f32>(rune_linear_to_srgb(all.rgb / all.a), all.a));
}
