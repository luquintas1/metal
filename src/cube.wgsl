// The monitor as a block of metal that turns: one workspace on a face, the next one on the face beside it.
// With nothing of it pushed back it is the picture, pixel by pixel: nobody may see when it takes the place of the
// real screen, nor when it leaves.
//
// The width of the monitor is 1, and the middle of the block is where everything is counted from.
//
//   0: how far it was pushed back, 0..1   1: how much it has turned, 0..1   2: 0 hides it
//   3: the side the next one comes from, 1 or -1   4..7: the color   8: whether there is a picture of the next one

const FAR: f32 = 0.58;

struct Block {
    size: vec3<f32>, // Half of it, without the round edges
    round: f32,
    c: f32,
    s: f32,
}

fn block(tall: f32) -> Block {
    var b: Block;
    // Rounder than what a number of the graphics card can still tell, or the side it faces is lost near the end
    b.round = max(0.018 * rune_param(0), 0.0004);
    b.size = vec3<f32>(0.5, tall * 0.5, 0.5) - b.round;
    let a = rune_param(3) * rune_param(1) * TAU * 0.25;
    b.c = cos(a);
    b.s = sin(a);
    return b;
}

fn inside(b: Block, v: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(b.c * v.x + b.s * v.z, v.y, b.c * v.z - b.s * v.x);
}

fn outside(b: Block, v: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(b.c * v.x - b.s * v.z, v.y, b.s * v.x + b.c * v.z);
}

// How far along the ray the block is, or -1. After "rounded box - intersection" by Inigo Quilez
fn hit(b: Block, from: vec3<f32>, to: vec3<f32>) -> f32 {
    let m = 1.0 / to;
    let n = m * from;
    let k = abs(m) * (b.size + b.round);
    let t1 = -n - k;
    let t2 = -n + k;
    let near = max(max(t1.x, t1.y), t1.z);
    if (near > min(min(t2.x, t2.y), t2.z) || near < 0.0) { return -1.0; }
    var p = from + near * to;
    let s = select(vec3<f32>(-1.0), vec3<f32>(1.0), p >= vec3<f32>(0.0));
    let ro = from * s;
    let rd = to * s;
    p = p * s - b.size;
    p = max(p.xyz, p.yzx);
    if (min(min(p.x, p.y), p.z) < 0.0) { return near; }

    let oc = ro - b.size;
    let dd = rd * rd;
    let oo = oc * oc;
    let od = oc * rd;
    let r2 = b.round * b.round;
    var t = 1e20;
    let q = od.x + od.y + od.z;
    let h = q * q - (oo.x + oo.y + oo.z - r2);
    if (h > 0.0) { t = -q - sqrt(h); }
    let ea = dd.yzx + dd.zxy;
    let eb = od.yzx + od.zxy;
    let eh = eb * eb - ea * (oo.yzx + oo.zxy - r2);
    let et = (-eb - sqrt(max(eh, vec3<f32>(0.0)))) / ea;
    let at = abs(ro + rd * et);
    if (eh.x > 0.0 && et.x > 0.0 && et.x < t && at.x < b.size.x) { t = et.x; }
    if (eh.y > 0.0 && et.y > 0.0 && et.y < t && at.y < b.size.y) { t = et.y; }
    if (eh.z > 0.0 && et.z > 0.0 && et.z < t && at.z < b.size.z) { t = et.z; }
    return select(t, -1.0, t > 1e19);
}

fn now(uv: vec2<f32>) -> vec3<f32> {
    return rune_srgb_to_linear(rune_tex0_srgb(clamp(uv, vec2<f32>(0.0), vec2<f32>(1.0))).rgb);
}

fn next(uv: vec2<f32>) -> vec3<f32> {
    return rune_srgb_to_linear(rune_tex1_srgb(clamp(uv, vec2<f32>(0.0), vec2<f32>(1.0))).rgb);
}

fn tint() -> vec3<f32> {
    return vec3<f32>(rune_param(4), rune_param(5), rune_param(6));
}

// What is seen of the block where a ray meets it
fn surface(b: Block, p: vec3<f32>, ray: vec3<f32>, tall: f32) -> vec3<f32> {
    let side = rune_param(3);
    let over = max(abs(p) - b.size, vec3<f32>(0.0)) * sign(p);
    let n = over / max(length(over), 1e-6);
    let world = outside(b, n);
    let facing = clamp(-dot(world, ray), 0.0, 1.0);
    let edge = pow(1.0 - facing, 5.0);

    let steel = mix(vec3<f32>(0.62), tint(), 0.45);
    let light = studio(reflect(ray, world));
    let c = (steel + (1.0 - steel) * edge) * light;
    let bare = select(c, 0.78 + 0.22 * (1.0 - exp((0.78 - c) / 0.22)), c > vec3<f32>(0.78));

    let v = 0.5 - p.y / tall;
    var shown = bare;
    var flat_part = 0.0;
    if (n.z > 0.7) {
        shown = now(vec2<f32>(p.x + 0.5, v));
        flat_part = n.z;
    } else if (n.x * side > 0.7 && rune_param(8) > 0.5) {
        shown = next(vec2<f32>(0.5 - side * p.z, v));
        flat_part = n.x * side;
    }
    // The picture is under glass, and gets darker as it turns away
    let k = rune_param(0);
    let lit = shown * mix(1.0, 0.4 + 0.6 * facing, k) + light * (0.035 + 0.5 * edge) * k;
    return mix(bare, lit, smoothstep(0.93, 0.985, flat_part));
}

fn scene(p: vec2<f32>, tall: f32) -> vec3<f32> {
    let k = rune_param(0);
    let b = block(tall);
    let eye = 1.4 * max(1.0, tall);
    let tilt = 0.15 * k;
    let ct = cos(tilt);
    let st = sin(tilt);
    let deep = eye + 0.5 + FAR * k;
    let from = vec3<f32>(0.0, st * deep, ct * deep);
    var ray = vec3<f32>(p.x, ct * p.y - st * eye, -st * p.y - ct * eye);
    ray = normalize(ray + vec3<f32>(1e-5));

    // A dark room, with a light of the accent color behind the block
    var room = vec3<f32>(0.006, 0.0065, 0.008) + tint() * 0.045 * exp(-dot(p, p) * 3.2);
    var start = from;
    var much = 1.0;
    var t = hit(b, inside(b, start), inside(b, ray) + vec3<f32>(1e-6));
    if (t < 0.0) {
        if (ray.y > -0.001) { return room; }
        // and a floor that shines
        start = from + ray * ((-tall * 0.5 - 0.03 - from.y) / ray.y);
        ray.y = -ray.y;
        t = hit(b, inside(b, start), inside(b, ray) + vec3<f32>(1e-6));
        if (t < 0.0) { return room; }
        much = 0.24 * exp(-t * 3.4);
    } else {
        room = vec3<f32>(0.0);
    }
    return room + surface(b, inside(b, start + ray * t), ray, tall) * much;
}

@fragment
fn fs_main(in: RuneShaderIn) -> @location(0) vec4<f32> {
    let seen = rune_param(2);
    if (seen <= 0.0) { return vec4<f32>(0.0); }
    var rgb: vec3<f32>;
    if (rune_param(0) <= 0.0) {
        if (rune_param(1) < 0.5) { rgb = rune_tex0_srgb(in.uv).rgb; } else { rgb = rune_tex1_srgb(in.uv).rgb; }
    } else {
        let tall = u_rune.size.y / u_rune.size.x;
        let pixel = 1.0 / u_rune.pixel_size.x;
        let p = vec2<f32>(in.uv.x - 0.5, (0.5 - in.uv.y) * tall - 0.022 * rune_param(0));
        // Four rays for each pixel, or the edges and small letters would crawl
        var sum = vec3<f32>(0.0);
        var at = vec2<f32>(-0.125, -0.375);
        for (var i = 0; i < 4; i++) {
            sum += scene(p + at * pixel, tall);
            at = vec2<f32>(-at.y, at.x);
        }
        rgb = rune_linear_to_srgb(sum * 0.25);
    }
    return rune_from_srgb(vec4<f32>(rgb, seen));
}
