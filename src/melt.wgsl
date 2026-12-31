// A window that melts and runs into its icon in the dock. The picture of the window turns into metal from the side
// of the dock, what was written on it stays for a while as relief, and then it is a liquid that thins on the way.
// At 0 it is the picture, pixel by pixel: it takes the place of the real one, and nobody may see when.
//
// Everything is thought along the way to the dock: x is how far, y is across. With the dock at the bottom they swap.
//
//   0: how melted, 0..1   1: 0 hides it   2: the dock is at the bottom   3: how round its corners are   4..7: the window, x, y, w, h
//   8..11: the icon, the same   12..15: the color

fn swap(p: vec2<f32>) -> vec2<f32> {
    return select(p, p.yx, rune_param(2) > 0.5);
}

struct Way {
    from: f32,   // The window along the way
    to: f32,
    middle: f32, // and across it
    half: f32,
    end: f32,    // The icon
    at: f32,
    small: f32,
    t: f32,
    form: f32,   // How much of a funnel it is
    head: f32,   // Where the liquid begins and ends now
    tail: f32,
}

fn way() -> Way {
    var w: Way;
    let a = swap(vec2<f32>(rune_param(4), rune_param(5)));
    let size = swap(vec2<f32>(rune_param(6), rune_param(7)));
    let b = swap(vec2<f32>(rune_param(8), rune_param(9)));
    let icon = swap(vec2<f32>(rune_param(10), rune_param(11)));
    w.from = a.x;
    w.to = a.x + size.x;
    w.half = size.y * 0.5;
    w.middle = a.y + w.half;
    w.small = icon.y * 0.5;
    w.end = b.x + icon.x * 0.5;
    w.at = b.y + w.small;
    w.t = rune_param(0);
    w.form = smoothstep(0.1, 0.48, w.t);
    let first = smoothstep(0.1, 0.5, w.t);
    let last = clamp((w.t - 0.26) / 0.74, 0.0, 1.0);
    w.head = mix(w.to, w.end, first * first);
    w.tail = mix(w.from, w.end, last * last * (1.6 - 0.6 * last));
    return w;
}

fn narrow(w: Way, s: f32) -> f32 {
    return smoothstep(mix(w.from, w.to, 0.25), w.end - w.small, s);
}

// Half of how wide it is at a place of the way, and where its middle is
fn wide(w: Way, s: f32) -> vec2<f32> {
    let k = narrow(w, s);
    let half = mix(w.half, mix(w.half, w.small * 0.62, k), w.form);
    let wave = sin(s * 0.03 - w.t * 20.0) * min(half * 0.12, 7.0) * w.form;
    let sway = sin(s * 0.011 + w.t * 8.0) * 22.0 * k * (1.0 - k) * 4.0 * w.form * (1.0 - w.t);
    return vec2<f32>(max(half + wave, 1.0), mix(w.middle, w.at, k * w.form) + sway);
}

// The side of the dock does not leave all at once: some of it runs ahead
fn front(w: Way, c: f32) -> f32 {
    let n = sin(c * 0.021 + 1.3) + 0.6 * sin(c * 0.047 + 4.0) + 0.35 * sin(c * 0.093);
    return w.head + n * min(46.0, (w.to - w.from) * 0.1) * 4.0 * w.form * (1.0 - w.form);
}

fn box(q: vec2<f32>, half: vec2<f32>, round: f32) -> f32 {
    let d = abs(q) - half + round;
    return min(max(d.x, d.y), 0.0) + length(max(d, vec2<f32>(0.0))) - round;
}

fn join(a: f32, b: f32, k: f32) -> f32 {
    let h = max(k - abs(a - b), 0.0) / k;
    return min(a, b) - h * h * k * 0.25;
}

fn shape(w: Way, p: vec2<f32>) -> f32 {
    let head = front(w, p.y);
    let x = wide(w, clamp(p.x, w.tail, max(head, w.tail)));
    let half = vec2<f32>(max((head - w.tail) * 0.5, 0.0), x.x);
    let round = min(max(90.0 * smoothstep(0.0, 0.4, w.t), rune_param(3)), min(half.x, half.y));
    var d = box(vec2<f32>(p.x - (head + w.tail) * 0.5, p.y - x.y), half, round);
    // What is left behind, and follows
    let late = smoothstep(0.42, 0.6, w.t) * (1.0 - smoothstep(0.88, 1.0, w.t));
    if (late > 0.0) {
        for (var i = 0; i < 3; i++) {
            let k = f32(i);
            let s = max(w.tail - (26.0 + 34.0 * k) * late, w.from);
            let y = wide(w, s);
            let to = vec2<f32>(s, y.y + (k - 1.0) * 0.45 * y.x);
            d = join(d, length(p - to) - (13.0 - 3.0 * k) * late, 16.0);
        }
    }
    return d;
}

// How the surface of the liquid leans: waves that bend the next ones
fn lean(p: vec2<f32>, t: f32) -> vec2<f32> {
    var q = p / 70.0;
    var out = vec2<f32>(0.0);
    var high = 1.0;
    for (var i = 0; i < 4; i++) {
        let k = f32(i);
        q += 0.75 * sin(q.yx * 1.25 + vec2<f32>(t * 5.0 + k * 1.9, k * 2.3 - t * 4.0));
        out += high * cos(q + vec2<f32>(t * 3.0, -t * 2.6));
        q = turn(q, 1.1) * 1.45;
        high *= 0.55;
    }
    return out;
}

fn picture(uv: vec2<f32>) -> vec3<f32> {
    return rune_srgb_to_linear(rune_tex0_srgb(clamp(uv, vec2<f32>(0.0), vec2<f32>(1.0))).rgb);
}

fn light(uv: vec2<f32>) -> f32 {
    return sqrt(dot(picture(uv), vec3<f32>(0.21, 0.72, 0.07)));
}

@fragment
fn fs_main(in: RuneShaderIn) -> @location(0) vec4<f32> {
    let w = way();
    if (rune_param(1) <= 0.0 || w.t >= 1.0) { return vec4<f32>(0.0); }
    let screen = in.uv * u_rune.size;
    let sharp = u_rune.pixel_size.x / u_rune.size.x;
    let p = swap(screen);
    if (p.x < w.from - 24.0 || p.x > w.end + w.small + 60.0) { return vec4<f32>(0.0); }

    var d = shape(w, p);
    if (d > 60.0) { return vec4<f32>(0.0); }
    let e = 0.6;
    let g = vec2<f32>(shape(w, p + vec2<f32>(e, 0.0)) - shape(w, p - vec2<f32>(e, 0.0)), shape(w, p + vec2<f32>(0.0, e)) - shape(w, p - vec2<f32>(0.0, e))) / (2.0 * e);
    // Where it is bent, what was measured is longer than the way there
    let steepness = max(length(g), 1.0);
    d /= steepness;

    let x = wide(w, p.x);
    let along = clamp((p.x - w.tail) / max(front(w, p.y) - w.tail, 1.0), 0.0, 1.0);
    let uv = swap(vec2<f32>(along, (p.y - x.y) / x.x * 0.5 + 0.5));
    let seen = picture(uv);
    // It gets hot from the side of the dock
    let hot = smoothstep(0.0, 1.0, w.t * 5.2 - (1.0 - along) * 0.75);
    let tint = vec3<f32>(rune_param(12), rune_param(13), rune_param(14));

    var rgb = seen;
    if (hot > 0.0) {
        let one = 1.5 / max(vec2<f32>(rune_param(6), rune_param(7)), vec2<f32>(1.0));
        let relief = vec2<f32>(light(uv + vec2<f32>(one.x, 0.0)) - light(uv - vec2<f32>(one.x, 0.0)), light(uv + vec2<f32>(0.0, one.y)) - light(uv - vec2<f32>(0.0, one.y)));
        let bevel = min(38.0, x.x * 0.9);
        let edge = 1.0 - clamp(-d / bevel, 0.0, 1.0);
        var n = swap(g / steepness) * edge * edge * 0.95 - relief * 1.1 * (1.0 - w.form) + lean(screen, w.t) * 0.17;
        n = n * hot;
        n.y = -n.y;
        let up = sqrt(max(1.0 - dot(n, n), 0.05));
        let color = mix(tint, seen + 0.12, 0.55 * (1.0 - w.form));
        rgb = mix(seen, metal(normalize(vec3<f32>(n, up)), color), hot);
        // Where it is melting right now
        rgb += tint * 1.6 * hot * (1.0 - hot) * (1.0 - w.form);
    }
    let a = clamp(0.5 - d * sharp, 0.0, 1.0);
    let glow = 0.3 * exp(-max(d, 0.0) / 7.0) * smoothstep(0.05, 0.3, w.t) * (1.0 - smoothstep(0.85, 1.0, w.t));
    let all = a + glow * (1.0 - a);
    if (all <= 0.0) { return vec4<f32>(0.0); }
    return rune_from_srgb(vec4<f32>(rune_linear_to_srgb((rgb * a + tint * glow * (1.0 - a)) / all), all));
}
