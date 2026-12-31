// The pool that dances: metal at the bottom of the screen, and each program is a column that comes out of it, as high
// as its volume. The surface has the bass at the left, the voices in the middle and the treble at the right.
//
//   each program: x, where it ends at the top, half of how wide, how loud

fn soft(a: f32, b: f32, k: f32) -> f32 {
    let h = max(k - abs(a - b), 0.0) / k;
    return min(a, b) - h * h * k * 0.25;
}

fn surface(x: f32) -> f32 {
    let t = rune_param(40);
    let at = x / u_rune.size.x;
    let bass = rune_param(41) * (1.0 - smoothstep(0.1, 0.65, at));
    let voice = rune_param(42) * exp(-pow((at - 0.5) / 0.28, 2.0));
    let treble = rune_param(43) * smoothstep(0.4, 0.9, at);
    var h = 4.0 * sin(x / 130.0 + t * 0.9) + 3.0 * sin(x / 71.0 - t * 1.3);
    h += bass * 30.0 * sin(x / 95.0 - t * 3.1) + voice * 18.0 * sin(x / 44.0 + t * 4.3) + treble * 10.0 * sin(x / 19.0 - t * 6.1);
    return u_rune.size.y - rune_param(48) - h * rune_param(49);
}

fn column(p: vec2<f32>, i: u32) -> f32 {
    let b = ball(i);
    if (b.z < 1.0) { return 1e4; }
    let wide = b.z * (1.0 + 0.16 * b.w * rune_param(49) * sin(p.y / 36.0 + rune_param(40) * 5.0 + f32(i) * 1.7));
    let half = vec2<f32>(wide, (u_rune.size.y + 200.0 - b.y) * 0.5);
    let round = b.z * 0.98;
    let d = abs(p - vec2<f32>(b.x, b.y + half.y)) - half + round;
    return min(max(d.x, d.y), 0.0) + length(max(d, vec2<f32>(0.0))) - round;
}

fn drop(p: vec2<f32>, j: u32) -> f32 {
    let r = rune_param(60u + j);
    if (r < 0.5) { return 1e4; }
    return length(p - vec2<f32>(rune_param(52u + j * 2u), rune_param(53u + j * 2u))) - r;
}

fn liquid(p: vec2<f32>) -> f32 {
    var d = (surface(p.x) - p.y) * 0.85;
    for (var i = 0u; i < COUNT; i++) { d = soft(d, column(p, i), 46.0); }
    for (var j = 0u; j < 4u; j++) { d = soft(d, drop(p, j), 26.0); }
    return d;
}

@fragment
fn fs_main(in: RuneShaderIn) -> @location(0) vec4<f32> {
    let p = in.uv * u_rune.size;
    let t = rune_param(40);
    let sharp = u_rune.pixel_size.x / u_rune.size.x;
    let d = liquid(p);
    var out = smoke(p);
    // Far from all of it there is only smoke
    if (d > 90.0) { return finish(out); }

    // The color of the nearest, running into the next
    var sum = exp(-max((surface(p.x) - p.y) + 30.0, 0.0) / 26.0) + 1e-5;
    var c = unpack(50u) * sum;
    var loud = 0.25 * sum;
    var mine = 0.0;
    // Under the surface they are all the same metal
    let under = exp(-max(p.y - surface(p.x) - 10.0, 0.0) / 34.0);
    for (var i = 0u; i < COUNT; i++) {
        let at = column(p, i);
        let w = exp(-max(at + 12.0, 0.0) / 14.0) * 1.6 * under;
        sum += w;
        c += unpack(32u + i) * w;
        loud += ball(i).w * w;
        if (i32(i) == i32(rune_param(46))) { mine = w; }
    }
    c /= sum;
    loud /= sum;

    let e = 0.8;
    let g = vec2<f32>(liquid(p + vec2<f32>(e, 0.0)) - liquid(p - vec2<f32>(e, 0.0)), liquid(p + vec2<f32>(0.0, e)) - liquid(p - vec2<f32>(0.0, e))) / (2.0 * e);
    // A drop is as round as it is big
    var thick = 40.0;
    for (var j = 0u; j < 4u; j++) {
        if (drop(p, j) < 2.0) { thick = clamp(rune_param(60u + j), 4.0, 40.0); }
    }
    let steep = 1.0 - clamp(-d / thick, 0.0, 1.0);
    var edge = g * steep;
    edge *= min(1.0, 0.95 / max(length(edge), 1e-4));
    let waves = lean(p, t) * (0.16 + 0.14 * loud) * vec2<f32>(1.0, -1.0);
    let n = normalize(vec3<f32>(edge.x, -edge.y, sqrt(max(1.0 - dot(edge, edge), 0.05))) + vec3<f32>(waves, 0.0));
    var body = metal(n, oiled(c, n));
    body += c * loud * 0.22 * (1.0 - steep);
    // It gets dark far from the light
    body *= mix(1.0, 0.4, smoothstep(0.0, 150.0, p.y - surface(p.x)));
    let rim = smoothstep(7.0, 1.0, -d) * smoothstep(0.35, 0.7, mine / sum);
    body = mix(body, vec3<f32>(1.0), rim * 0.6);
    out += c * exp(-max(d, 0.0) / 22.0) * (1.0 - clamp(d / 90.0, 0.0, 1.0)) * (0.06 + 0.18 * loud);
    return finish(over(body, clamp(0.5 - d * sharp, 0.0, 1.0), out));
}
