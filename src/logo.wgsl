// "metal." as a hologram: wide letters of light, with a trail of it that fades behind them, and for the
// dot a small gyroscope like the one of the clock (`dial.wgsl`). It is a pile of flat pictures, one
// behind the other, that each ray goes through. The letters are in `letters.wgsl`.
//
//   0: how far it is turned, in radians   4..7: the color of the light

const DEEP: f32 = 1.15; // How far the trail goes
const LAYERS: i32 = 14;
const TILT: f32 = -0.32; // Seen a little from below, like a sign
const MIDDLE: vec2<f32> = vec2<f32>(3.68, 0.66);
const ROOM: vec2<f32> = vec2<f32>(7.75, 2.24); // What fits in the element

// From the one who looks to the letters. It turns around what is up for who looks, so the line they are
// on never goes up or down
fn enter(v: vec3<f32>, side: f32) -> vec3<f32> {
    let a = turn(v.xz, side);
    let b = turn(vec2<f32>(v.y, a.y), TILT);
    return vec3<f32>(a.x, b.x, b.y);
}

// What is in front, over what is behind. Both already have their alpha in them
fn over(front: vec4<f32>, back: vec4<f32>) -> vec4<f32> {
    return front + back * (1.0 - front.a);
}

@fragment
fn fs_main(in: RuneShaderIn) -> @location(0) vec4<f32> {
    let size = u_rune.pixel_size;
    let one = max(ROOM.x / size.x, ROOM.y / size.y);
    let at = (in.uv - vec2<f32>(0.5)) * size * vec2<f32>(1.0, -1.0) * one;
    let side = rune_param(0);
    let from = enter(vec3<f32>(at, 0.0), side) + vec3<f32>(MIDDLE, 0.0);
    let dir = enter(vec3<f32>(0.0, 0.0, -1.0), side);
    let tint = vec3<f32>(rune_param(4), rune_param(5), rune_param(6));
    let white = mix(tint, vec3<f32>(1.0), 0.75);
    var out = vec4<f32>(0.0);
    // The trail, from its end
    for (var i = LAYERS; i > 0; i--) {
        let k = f32(i) / f32(LAYERS);
        let p = from + dir * ((-DEEP * k - from.z) / dir.z);
        let a = clamp(0.5 - word(p.xy) / one, 0.0, 1.0) * 0.3 * (1.0 - k) * (1.0 - k);
        out = over(vec4<f32>(tint * a, a), out);
    }
    // The letters, with a light that crosses them when they turn
    let p = from - dir * (from.z / dir.z);
    let d = word(p.xy);
    let sheen = exp(-pow((p.x - 3.7 + 0.7 * p.y - 9.0 * (side - 0.05)) / 0.9, 2.0));
    let shine = mix(0.8, 1.0, clamp(p.y / 1.2, 0.0, 1.0)) + 0.25 * sheen;
    let a = clamp(0.5 - d / one, 0.0, 1.0);
    out = over(vec4<f32>(min(white * shine, vec3<f32>(1.0)) * a, a), out);

    // The ring around the dot is turned against the letters
    let n = normalize(vec3<f32>(0.75, 0.3, 0.75));
    let facing = dot(dir, n);
    let q = from + dir * (dot(DOT - from, n) / select(facing, -0.01, abs(facing) < 0.01)) - DOT;
    // Seen from its edge it would be thinner than a pixel, and only leave crumbs
    let ring = clamp(0.5 - (abs(length(q) - 0.44) - 0.075) / one, 0.0, 1.0) * 0.8 * smoothstep(0.15, 0.4, abs(facing));
    out = over(vec4<f32>(tint * ring, ring), out);
    let core = clamp(0.5 - (length(from.xy + dir.xy * (dot(DOT - from, dir)) - DOT.xy) - 0.17) / one, 0.0, 1.0);
    out = over(vec4<f32>(vec3<f32>(core), core), out);
    if (out.a <= 0.0) { return vec4<f32>(0.0); }
    return rune_from_srgb(vec4<f32>(rune_linear_to_srgb(out.rgb / out.a), out.a));
}
