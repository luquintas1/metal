// The drop of metal around the picked window of Alt+Tab (`flight.rs`). There are two places, one that runs ahead and
// one that stays behind: together they are one liquid, so it stretches from a picture to the next one, and closes
// around it. The panel of the strip, and what is typed, have a still one of their own.
//
//   0: 0 hides it, 1 shows it   1: half of how thick it is   2: how round   3: 1 when it flows by itself
//   4..7: the place ahead, x, y, w, h   8..11: the one behind   12..15: the color   16..19: the other piece
//   20: how much of that one is seen   21: how round it is

fn box(p: vec2<f32>, r: vec4<f32>, round: f32) -> f32 {
    let half = r.zw * 0.5;
    let k = min(round, min(half.x, half.y));
    let d = abs(p - r.xy - half) - half + k;
    return min(max(d.x, d.y), 0.0) + length(max(d, vec2<f32>(0.0))) - k;
}

fn place(at: u32) -> vec4<f32> {
    return vec4<f32>(rune_param(at), rune_param(at + 1u), rune_param(at + 2u), rune_param(at + 3u));
}

// How far apart the two are, 0..1
fn apart() -> f32 {
    let far = abs(place(4u) - place(8u));
    return clamp((length(far.xy) + 0.5 * length(far.zw)) / 260.0, 0.0, 1.0);
}

fn body(p: vec2<f32>, far: f32) -> f32 {
    let a = box(p, place(4u), rune_param(2));
    let b = box(p, place(8u), rune_param(2));
    // With nothing between them it adds nothing: at rest it is exactly around the picture
    let k = max(90.0 * far, 0.001);
    let h = max(k - abs(a - b), 0.0) / k;
    return min(a, b) - h * h * k * 0.25;
}

// Slow bulges that go around, and quick ones while it runs
fn swell(p: vec2<f32>, far: f32) -> f32 {
    let t = u_rune.time * rune_param(3);
    let slow = sin(p.x * 0.021 + t * 1.3) * cos(p.y * 0.026 - t * 1.1) + 0.5 * sin((p.x + p.y) * 0.043 - t * 1.9);
    let quick = sin(p.x * 0.05 - p.y * 0.04 + t * 7.0) + sin(p.y * 0.07 + p.x * 0.02 - t * 5.0);
    return 0.26 * slow + 0.3 * far * quick;
}

// Round, seen from the front: `d` from its middle, `g` the way out of it
fn tube(p: vec2<f32>, d: f32, g: vec2<f32>, thick: f32, tint: vec3<f32>, sharp: f32) -> vec4<f32> {
    let a = clamp(0.5 - (abs(d) - thick) * sharp, 0.0, 1.0);
    let glow = 0.34 * exp(-max(abs(d) - thick, 0.0) / 7.0);
    let all = a + glow * (1.0 - a);
    let x = clamp(d / thick, -0.98, 0.98);
    let t = u_rune.time * rune_param(3);
    let ripple = 0.22 * vec2<f32>(sin(p.y * 0.09 + p.x * 0.03 + t * 2.0), cos(p.x * 0.08 - p.y * 0.02 - t * 1.6));
    var n = g * x + ripple * (1.0 - x * x);
    n.y = -n.y;
    let up = sqrt(max(1.0 - dot(n, n), 0.04));
    let rgb = metal(normalize(vec3<f32>(n, up)), mix(tint, vec3<f32>(0.9), 0.12)) + tint * 0.06;
    return vec4<f32>((rgb * a + tint * glow * (1.0 - a)) / max(all, 0.0001), all);
}

@fragment
fn fs_main(in: RuneShaderIn) -> @location(0) vec4<f32> {
    let seen = rune_param(0);
    let other = rune_param(20);
    if (seen <= 0.0 && other <= 0.0) { return vec4<f32>(0.0); }
    let p = in.uv * u_rune.size;
    let sharp = u_rune.pixel_size.x / u_rune.size.x;
    let tint = vec3<f32>(rune_param(12), rune_param(13), rune_param(14));
    var out = vec4<f32>(0.0);
    let e = 0.7;

    if (other > 0.0) {
        let r = place(16u);
        let round = rune_param(21);
        let d = box(p, r, round);
        if (abs(d) < 36.0) {
            let g = vec2<f32>(box(p + vec2<f32>(e, 0.0), r, round) - box(p - vec2<f32>(e, 0.0), r, round), box(p + vec2<f32>(0.0, e), r, round) - box(p - vec2<f32>(0.0, e), r, round)) / (2.0 * e);
            out = tube(p, d, g, rune_param(1) * 0.6, tint, sharp);
            out.a *= other;
        }
    }
    if (seen > 0.0) {
        let far = apart();
        let raw = body(p, far);
        if (abs(raw) < 44.0) {
            let g = vec2<f32>(body(p + vec2<f32>(e, 0.0), far) - body(p - vec2<f32>(e, 0.0), far), body(p + vec2<f32>(0.0, e), far) - body(p - vec2<f32>(0.0, e), far)) / (2.0 * e);
            let thick = rune_param(1) * (1.0 + swell(p, far) + 0.7 * far);
            // It grows outwards: the picture stays whole
            let ring = tube(p, raw - thick + 1.0, g, thick, tint, sharp);
            let a = ring.a * seen;
            let all = a + out.a * (1.0 - a);
            out = vec4<f32>((ring.rgb * a + out.rgb * out.a * (1.0 - a)) / max(all, 0.0001), all);
        }
    }
    if (out.a <= 0.0) { return vec4<f32>(0.0); }
    return rune_from_srgb(vec4<f32>(rune_linear_to_srgb(out.rgb), out.a));
}
