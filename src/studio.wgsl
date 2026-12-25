// What the small pieces in 3D share (`dial.wgsl` and `logo.wgsl`): it goes before each of them.

const TAU: f32 = 6.2831853;

fn turn(p: vec2<f32>, a: f32) -> vec2<f32> {
    let c = cos(a);
    let s = sin(a);
    return vec2<f32>(c * p.x + s * p.y, c * p.y - s * p.x);
}

// The one of the bunny (`bunny.wgsl`), so they match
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

// From the one who looks, at +z, to a piece that is turned to its side and seen from above, and back
fn into(v: vec3<f32>, side: f32, tilt: f32) -> vec3<f32> {
    let a = turn(v.yz, tilt);
    let b = turn(vec2<f32>(v.x, a.y), side);
    return vec3<f32>(b.x, a.x, b.y);
}

fn outof(v: vec3<f32>, side: f32, tilt: f32) -> vec3<f32> {
    let b = turn(v.xz, -side);
    let a = turn(vec2<f32>(v.y, b.y), -tilt);
    return vec3<f32>(b.x, a.x, a.y);
}

// Metal of this color, where it faces `n`. White at the edges, and never burnt
fn metal(n: vec3<f32>, tint: vec3<f32>) -> vec3<f32> {
    let c = (tint + (1.0 - tint) * pow(clamp(1.0 - n.z, 0.0, 1.0), 5.0)) * studio(reflect(vec3<f32>(0.0, 0.0, -1.0), n));
    return select(c, 0.78 + 0.22 * (1.0 - exp((0.78 - c) / 0.22)), c > vec3<f32>(0.78));
}
