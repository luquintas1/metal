// The clock, in 3D and without hands: two rings around a core of light, like a gyroscope. The outer one
// lights up with the minutes and the inner one with the hours, both from the top. Each pixel looks for
// them along a ray.
//
//   0: the hour, 0..1 of its turn   1: the minute, 0..1 of its turn
//   4..7: the color

const VIEW: f32 = 2.1; // What fits in the element
const SIDE: f32 = -0.35; // Turned to the right
const TILT: f32 = 0.45; // Seen from above

fn ring(p: vec3<f32>, r: f32, wide: f32) -> f32 {
    return length(vec2<f32>(length(p.xy) - r, p.z)) - wide;
}

// 1 where a ring is lit
fn lit(p: vec2<f32>, full: f32) -> f32 {
    let at = fract(atan2(p.x, p.y) / TAU + 1.0);
    return step(at, max(full, 0.02));
}

// The inner ring is turned against the outer one
fn gyro(p: vec3<f32>) -> vec3<f32> {
    let a = turn(p.xz, 0.85);
    return vec3<f32>(a.x, p.y, a.y);
}

// How far, and of what: 0 the minutes, 1 the hours, 2 the core
fn scene(p: vec3<f32>) -> vec2<f32> {
    var out = vec2<f32>(ring(p, 0.88, 0.125), 0.0);
    let inner = ring(gyro(p), 0.52, 0.1);
    if (inner < out.x) { out = vec2<f32>(inner, 1.0); }
    let core = length(p) - 0.18;
    if (core < out.x) { out = vec2<f32>(core, 2.0); }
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

// In light and not in sRGB, so the rays of a pixel can be added
fn shade(at: vec2<f32>) -> vec4<f32> {
    let from = into(vec3<f32>(at, 2.0), SIDE, TILT);
    let dir = into(vec3<f32>(0.0, 0.0, -1.0), SIDE, TILT);
    let tint = vec3<f32>(rune_param(4), rune_param(5), rune_param(6));
    let glow = mix(tint, vec3<f32>(1.0), 0.6);
    var t = 0.7;
    for (var i = 0; i < 48; i++) {
        let p = from + dir * t;
        let hit = scene(p);
        if (hit.x < 0.003) {
            let n = outof(normal(p), SIDE, TILT);
            if (hit.y > 1.5) { return vec4<f32>(glow, 1.0); }
            var on = lit(p.xy, rune_param(1));
            if (hit.y > 0.5) { on = lit(gyro(p).xy, rune_param(0)); }
            // What is off is only a trace of it, like in the bars beside it
            let a = mix(0.26, 1.0, on);
            return vec4<f32>(mix(metal(n, tint), glow * (0.62 + 0.38 * n.z), on) * a, a);
        }
        t += hit.x * 0.85;
        if (t > 3.4) { break; }
    }
    return vec4<f32>(0.0);
}

@fragment
fn fs_main(in: RuneShaderIn) -> @location(0) vec4<f32> {
    let one = VIEW / min(u_rune.pixel_size.x, u_rune.pixel_size.y);
    let at = (in.uv - vec2<f32>(0.5)) * u_rune.pixel_size * vec2<f32>(1.0, -1.0) * one;
    // So small that each pixel is the average of 16 rays
    var sum = vec4<f32>(0.0);
    for (var i = 0; i < 16; i++) {
        sum += shade(at + (vec2<f32>(f32(i % 4), f32(i / 4)) - 1.5) * one / 4.0);
    }
    sum /= 16.0;
    if (sum.a <= 0.0) { return vec4<f32>(0.0); }
    return rune_from_srgb(vec4<f32>(rune_linear_to_srgb(sum.rgb / sum.a), sum.a));
}
