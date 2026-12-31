// What the two mixers share (`lava.wgsl` and `pool.wgsl`), after `studio.wgsl`. All in points, y down.
//
//   0..31: each program, four numbers   32..39: its color, 0xrrggbb
//   40: how far it has flowed   41..43: bass, middle, treble   44: the beat, falling   45: how alive the music is
//   46: the picked one, or -1   47: how psychedelic   48: how high the pool is   49: whether it moves   50: the accent
//   51: how many programs   52..59: where four drops are   60..63: how big

const COUNT: u32 = 8u;

fn ball(i: u32) -> vec4<f32> {
    return vec4<f32>(rune_param(i * 4u), rune_param(i * 4u + 1u), rune_param(i * 4u + 2u), rune_param(i * 4u + 3u));
}

fn unpack(i: u32) -> vec3<f32> {
    let v = u32(rune_param(i));
    return rune_srgb_to_linear(vec3<f32>(f32(v >> 16u), f32((v >> 8u) & 255u), f32(v & 255u)) / 255.0);
}

fn rainbow(x: f32) -> vec3<f32> {
    return 0.5 + 0.5 * cos(TAU * (vec3<f32>(0.0, 0.33, 0.67) + x));
}

// How the surface of the liquid leans: waves that bend the next ones
fn lean(p: vec2<f32>, t: f32) -> vec2<f32> {
    var q = p / 52.0;
    var out = vec2<f32>(0.0);
    var high = 1.0;
    for (var i = 0; i < 4; i++) {
        let k = f32(i);
        q += 0.75 * sin(q.yx * 1.25 + vec2<f32>(t * 0.9 + k * 1.9, k * 2.3 - t * 0.7));
        out += high * cos(q + vec2<f32>(t * 0.5, -t * 0.45));
        q = turn(q, 1.1) * 1.45;
        high *= 0.55;
    }
    return out;
}

// The light of the club, behind everything. It follows how alive the music is, slowly: never a flash
fn smoke(p: vec2<f32>) -> vec3<f32> {
    let t = rune_param(40);
    var q = p / min(u_rune.size.x, u_rune.size.y) * 2.4;
    for (var i = 0; i < 4; i++) {
        let k = f32(i);
        q += 0.55 * sin(q.yx * (1.3 + 0.2 * k) + vec2<f32>(t * 0.35 + k * 2.1, k * 1.3 - t * 0.28));
    }
    let bands = 0.5 + 0.5 * sin(q.x * 1.9 + q.y * 1.3 + t * 0.4);
    let much = rune_param(47) * (0.035 + 0.2 * rune_param(45));
    return rainbow(q.x * 0.16 + q.y * 0.11 + t * 0.06) * bands * bands * much;
}

fn over(front: vec3<f32>, a: f32, back: vec3<f32>) -> vec3<f32> {
    return front * a + back * (1.0 - a);
}

// The colors of oil on the metal, more of them with the voices. What is gray, because it is muted, has none
fn oiled(tint: vec3<f32>, n: vec3<f32>) -> vec3<f32> {
    let much = rune_param(47) * (0.28 + 0.4 * rune_param(42));
    let gray = max(tint.r, max(tint.g, tint.b)) - min(tint.r, min(tint.g, tint.b));
    let some = clamp(much, 0.0, 0.7) * smoothstep(0.06, 0.25, gray);
    return mix(tint, rainbow(n.x * 0.35 + n.y * 0.5 + rune_param(40) * 0.12), some);
}

fn finish(c: vec3<f32>) -> vec4<f32> {
    // The desktop is still there, very dark
    return rune_from_srgb(vec4<f32>(rune_linear_to_srgb(c), 0.94));
}
