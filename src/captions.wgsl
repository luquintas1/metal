// The letters of the captions, of liquid metal. They come as plain text, and here each one gets a round body, what is
// around it in the studio, and a dark edge, as there is nothing behind them but the screen of the user.
// It goes after `studio.wgsl`.
//
//   0: how solid it is, 0..1: a sentence comes molten   1: how tall the letters are, in points
//   2: how much it flows, 0..1   3: another number for each sentence   4..7: the color

fn letter(uv: vec2<f32>) -> f32 {
    let inside = step(0.0, uv.x) * step(uv.x, 1.0) * step(0.0, uv.y) * step(uv.y, 1.0);
    return rune_sample(clamp(uv, vec2<f32>(0.0), vec2<f32>(1.0))).a * inside;
}

@fragment
fn fs_main(in: RuneShaderIn) -> @location(0) vec4<f32> {
    let solid = clamp(rune_param(0), 0.0, 1.0);
    let em = rune_param(1);
    let t = u_rune.time * rune_param(2);
    let seed = rune_param(3);
    let tint = vec3<f32>(rune_param(4), rune_param(5), rune_param(6));
    // In heights of a letter, with y down
    let one = vec2<f32>(em) / u_rune.size;
    let q = in.uv / one;

    // While it is molten it hangs, more in some places than in others
    let soft = (1.0 - solid) * (1.0 - solid);
    let hang = 0.5 + 0.5 * sin(q.x * 2.3 + seed * 1.7) * sin(q.x * 0.9 - seed);
    let uv = in.uv - vec2<f32>(sin(q.y * 5.0 + q.x) * 0.06, hang * 0.45) * soft * one;

    let own = letter(uv);
    // Which way the edge is, from what is around, and how much of it there is
    var slope = vec2<f32>(0.0);
    var near = 0.0;
    var wide = 0.0;
    for (var i = 0; i < 16; i = i + 1) {
        let a = f32(i) * TAU / 16.0;
        let way = vec2<f32>(cos(a), sin(a));
        let close = letter(uv + way * one * 0.045);
        let far = letter(uv + way * one * 0.1);
        slope = slope - way * (close * 1.3 + far * 0.7);
        near = near + close + far;
        // In a spiral: in rings it would show steps
        let out = sqrt((f32((i * 5) % 16) + 0.5) / 16.0);
        wide = wide + letter(uv + (way * out * 0.2 + vec2<f32>(0.0, -0.05)) * one);
    }
    slope = slope / 16.0;
    near = near / 32.0;
    wide = wide / 16.0;
    // Molten, the letters run into each other
    let drop = smoothstep(0.1, 0.32, near);
    let body = mix(own, max(own, drop), clamp(soft * 1.6, 0.0, 1.0));

    // A tube, with long waves that go along the sentence. y goes up in the studio
    let w = q * vec2<f32>(0.62, 1.5) + vec2<f32>(seed, seed * 0.6);
    let bent = w + 0.6 * sin(w.yx * 1.3 + vec2<f32>(t * 0.8, -t * 0.6));
    let waves = cos(bent * 1.7 + vec2<f32>(-t * 0.7, t * 0.4)) * vec2<f32>(0.2, 0.24);
    let n = normalize(vec3<f32>(slope.x * 1.5 + waves.x, -slope.y * 1.7 + waves.y + 0.16, 0.8));
    var c = metal(n, tint);
    // The horizon goes along each line, inside the letters: light above it, a thin dark shore, and the light of the
    // ground coming back below. It is what tells metal from paint
    let v = fract((q.y - 0.16) / 1.28);
    let shore = 0.56 + 0.05 * sin(q.x * 0.8 + t * 0.9 + seed) + 0.03 * sin(q.x * 2.1 - t * 1.3) + slope.x * 0.12;
    let d = v - shore;
    let sky = mix(tint * 0.82, vec3<f32>(1.0), 0.72 * smoothstep(-0.42, -0.02, d));
    let ground = mix(tint * 0.4, tint * 1.05, smoothstep(0.0, 0.24, d));
    let mirror = mix(sky, ground, smoothstep(-0.012, 0.02, d));
    // The edges that look up shine, and the others keep the color
    c = mix(mirror, c, 0.22) * (1.0 - 0.45 * clamp(slope.y * 1.6, 0.0, 1.0));
    c = c + (vec3<f32>(1.0) - c) * 0.6 * clamp(-slope.y * 1.5, 0.0, 1.0);
    // It is there to be read: never dark
    c = max(c, tint * 0.36);
    // A light that crosses it now and then
    let pass_ = fract(t * 0.09 + seed * 0.13) * 70.0 - 8.0;
    let gleam = exp(-pow((q.x + q.y * 0.5 - pass_) / 1.1, 2.0));
    c = min(c + (vec3<f32>(1.0) - c) * gleam * 0.5, vec3<f32>(1.0));

    // The edge, dark enough for a white window, and its shadow
    let edge = 0.9 * smoothstep(0.0, 0.3, near) * (0.35 + 0.65 * solid);
    let shade = 0.6 * smoothstep(0.0, 0.5, wide);
    let back = max(edge, shade);
    let all = body + back * (1.0 - body);
    if (all <= 0.002) { return vec4<f32>(0.0); }
    let color = (c * body + vec3<f32>(0.006, 0.006, 0.008) * back * (1.0 - body)) / all;
    return rune_from_srgb(vec4<f32>(rune_linear_to_srgb(color), all));
}
