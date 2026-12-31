// The lava lamp: each program is a ball of liquid metal. What is under the surface is where the sum of all of them is
// more than one. A ball alone is as big as it says; near another they run into each other, more with the bass.
//
//   each program: x, y, how big, how hot
//   52..59: how much the bass bends each one, that has no drops here   60, 61: the solid before and the one now
//   62: how far between both

struct Field {
    f: f32,
    n: vec2<f32>,
    c: vec3<f32>,
    heat: f32,
}

fn add(o: Field, v: vec2<f32>, r: f32, c: vec3<f32>, heat: f32, e: f32) -> Field {
    let w = pow(r * r / max(dot(v, v), 4.0), e);
    return Field(o.f + w, o.n + w * v / r, o.c + w * c, o.heat + w * heat);
}

// How a ball is with the bass: pulled to some sides and pushed in at others, about as big as before. The second is how
// it changes around, for the light. Below zero, as it swings back, it is the other way around
fn bent_by(v: vec2<f32>, i: u32, t: f32) -> vec2<f32> {
    let k = rune_param(52u + i);
    let a = atan2(v.y, v.x);
    let at = f32(i) * 2.1;
    let x = vec3<f32>(2.0 * a + t * 0.5 + at, 3.0 * a - t * 0.8 + at * 1.7, 5.0 * a + t * 1.1 - at);
    let much = vec3<f32>(0.24, 0.15, 0.07) * k;
    return vec2<f32>(1.0 + dot(much, cos(x)), -dot(much * vec3<f32>(2.0, 3.0, 5.0), sin(x)));
}

const PHI: f32 = 1.618034;

fn sided(x: vec3<f32>) -> vec3<f32> {
    return select(vec3<f32>(-1.0), vec3<f32>(1.0), x >= vec3<f32>(0.0));
}

// The face of a solid of Plato that is towards x, and how far out x is: 1 is on it. All of them are about as big
fn face(kind: i32, x: vec3<f32>) -> vec4<f32> {
    let a = abs(x);
    var n = vec3<f32>(0.0);
    var high = 1.0;
    if (kind == 0) { // Cube
        n = select(select(vec3<f32>(0.0, 0.0, 1.0), vec3<f32>(0.0, 1.0, 0.0), a.y > a.z), vec3<f32>(1.0, 0.0, 0.0), a.x > max(a.y, a.z));
        high = 0.80;
    } else if (kind == 2) { // Octahedron
        n = vec3<f32>(0.57735);
        high = 0.79;
    } else if (kind == 3) { // Tetrahedron, the only one that is not the same from behind
        let s = array<vec3<f32>, 4>(vec3<f32>(1.0), vec3<f32>(1.0, -1.0, -1.0), vec3<f32>(-1.0, 1.0, -1.0), vec3<f32>(-1.0, -1.0, 1.0));
        n = s[0];
        for (var i = 1; i < 4; i++) { if (dot(s[i], x) > dot(n, x)) { n = s[i]; } }
        n *= 0.57735;
        return vec4<f32>(n, dot(n, x) / 0.53);
    } else if (kind == 4) { // Dodecahedron
        let s = array<vec3<f32>, 3>(vec3<f32>(0.0, 1.0, PHI), vec3<f32>(1.0, PHI, 0.0), vec3<f32>(PHI, 0.0, 1.0));
        n = s[0];
        for (var i = 1; i < 3; i++) { if (dot(s[i], a) > dot(n, a)) { n = s[i]; } }
        n *= 0.525731;
        high = 0.92;
    } else { // Icosahedron
        let s = array<vec3<f32>, 4>(vec3<f32>(1.0), vec3<f32>(0.0, 1.0 / PHI, PHI), vec3<f32>(1.0 / PHI, PHI, 0.0), vec3<f32>(PHI, 0.0, 1.0 / PHI));
        n = s[0];
        for (var i = 1; i < 4; i++) { if (dot(s[i], a) > dot(n, a)) { n = s[i]; } }
        n *= 0.57735;
        high = 0.94;
    }
    return vec4<f32>(n * sided(x), dot(n, a) / high);
}

// How a solid is seen: where its face leans at v, and how far out of its outline v is, 1 on it. `m` turns it
fn solid(kind: i32, v: vec2<f32>, m: mat3x3<f32>) -> vec3<f32> {
    let x = vec3<f32>(v, 0.0) * m;
    let z = vec3<f32>(0.0, 0.0, 1.0) * m;
    // The least that it is out along the line of sight: between a face in front and one behind, until they meet
    let far = 4.0 * max(length(v), 0.01);
    var front = face(kind, x + z * far);
    var back = face(kind, x - z * far);
    var af = front.w - dot(front.xyz, z) * far * front.w / max(dot(front.xyz, x + z * far), 1e-5);
    var ab = back.w + dot(back.xyz, z) * far * back.w / max(dot(back.xyz, x - z * far), 1e-5);
    var bf = (front.w - af) / far;
    var bb = (ab - back.w) / far;
    var out = 0.0;
    for (var i = 0; i < 5; i++) {
        let at = (ab - af) / max(bf - bb, 1e-5);
        let here = x + z * at;
        let f = face(kind, here);
        out = f.w;
        let slope = dot(f.xyz, z) * f.w / max(dot(f.xyz, here), 1e-5);
        if (slope > 0.0) { bf = slope; af = f.w - slope * at; } else { bb = slope; ab = f.w - slope * at; }
    }
    // The face in front, from outside to it
    let inside = min(1.0, 0.97 / max(out, 1e-4));
    let q = x * inside;
    var at = 4.0;
    var n = z;
    for (var i = 0; i < 6; i++) {
        let f = face(kind, q + z * at);
        n = f.xyz;
        let slope = dot(f.xyz, z) * f.w / max(dot(f.xyz, q + z * at), 1e-5);
        if (slope < 1e-3 || f.w <= 1.0001) { break; }
        at -= (f.w - 1.0) / slope;
    }
    return vec3<f32>((m * n).xy, out);
}

fn turned(t: f32, i: u32) -> mat3x3<f32> {
    let a = t * 0.55 + f32(i) * 1.9;
    let b = t * 0.38 + f32(i) * 2.7 + 0.5;
    let y = mat3x3<f32>(cos(a), 0.0, -sin(a), 0.0, 1.0, 0.0, sin(a), 0.0, cos(a));
    let x = mat3x3<f32>(1.0, 0.0, 0.0, 0.0, cos(b), sin(b), 0.0, -sin(b), cos(b));
    return x * y;
}

@fragment
fn fs_main(in: RuneShaderIn) -> @location(0) vec4<f32> {
    let p = in.uv * u_rune.size;
    let t = rune_param(40);
    let bass = rune_param(41);
    let e = 2.7 - 1.1 * clamp(bass, 0.0, 1.0);
    // The edges are never a circle
    let bent = p + lean(p * 0.45, t * 0.6) * (3.0 + 5.0 * rune_param(42)) * rune_param(49);
    var o = Field(0.0, vec2<f32>(0.0), vec3<f32>(0.0), 0.0);
    var mine = 0.0;
    let count = max(u32(rune_param(51)), 1u);
    for (var i = 0u; i < COUNT; i++) {
        let b = ball(i);
        if (b.z > 1.0) {
            let before = o.f;
            let v = bent - b.xy;
            // Who plays is a solid. Far from it nobody can tell, and in the middle of a change it melts
            let near = 1.0 - smoothstep(2.0, 2.6, length(v) / b.z);
            let mixed = smoothstep(0.0, 1.0, rune_param(62));
            let much = smoothstep(0.2, 0.5, b.w) * near * rune_param(49) * (1.0 - 0.75 * sin(mixed * 3.14159));
            var shape = bent_by(v, i, t);
            shape = vec2<f32>(mix(shape.x, 1.0, 0.55 * much), shape.y * (1.0 - 0.55 * much));
            var r = b.z * shape.x * (1.0 + 0.12 * max(rune_param(52u + i), 0.0));
            var faces = vec2<f32>(0.0);
            if (much > 0.001) {
                let m = turned(t, i);
                let q = v / r;
                var seen = solid(i32(rune_param(61)), q, m);
                if (mixed < 1.0) { seen = mix(solid(i32(rune_param(60)), q, m), seen, mixed); }
                faces = seen.xy;
                r = mix(r, r * length(q) / max(seen.z, 1e-4), much * 0.94);
            }
            o = add(o, v, r, unpack(32u + i), b.w, e);
            // The side of a bump leans too
            let w = pow(r * r / max(dot(v, v), 4.0), e);
            o.n -= w * vec2<f32>(-v.y, v.x) / r * shape.y / shape.x;
            o.n += w * much * 0.88 * (faces - v / r);
            if (i32(i) == i32(rune_param(46))) { mine = o.f - before; }
        }
    }
    // The treble throws sparks, that go up and are gone
    let treble = rune_param(43) * rune_param(49);
    if (treble > 0.05) {
        for (var j = 0u; j < 12u; j++) {
            let i = j % COUNT;
            let b = ball(i);
            let k = f32(j);
            let life = fract(t * 0.45 + k * 0.377);
            let r = b.z * 0.13 * treble * b.w * sin(life * 3.14159);
            if (r > 0.8) {
                let a = k * 2.4 + t * 0.25;
                let at = b.xy + vec2<f32>(cos(a), sin(a) * 0.7) * b.z * (0.9 + 0.75 * life) - vec2<f32>(0.0, life * 50.0);
                o = add(o, bent - at, r, unpack(32u + i), 1.0, e);
            }
        }
    }
    // What is at the bottom of the lamp: the volume of the computer
    let high = rune_param(48) + (5.0 + 12.0 * bass) * (sin(p.x / 120.0 + t * 1.3) + 0.6 * sin(p.x / 53.0 - t * 1.9)) * rune_param(49);
    let deep = max(u_rune.size.y - p.y, 0.5);
    let w = pow(max(high, 1.0) / deep, 2.0 * e);
    o = Field(o.f + w, o.n + w * vec2<f32>(0.0, -deep / max(high, 1.0)), o.c + w * unpack(50u), o.heat + w * 0.35);

    let s = pow(max(o.f, 1e-6), -0.5 / e);
    let c = o.c / max(o.f, 1e-6);
    let heat = o.heat / max(o.f, 1e-6);
    var out = smoke(p);
    out += c * exp(-max(s - 1.0, 0.0) * 5.0) * (0.05 + 0.16 * heat);
    let a = clamp(0.5 - (s - 1.0) / max(fwidth(s), 1e-4), 0.0, 1.0);
    var edge = o.n / max(o.f, 1e-6);
    edge *= min(1.0, 0.95 / max(length(edge), 1e-4));
    // From above in the studio, y goes up
    let flat = vec3<f32>(edge.x, -edge.y, sqrt(max(1.0 - dot(edge, edge), 0.05)));
    let waves = lean(p, t) * (0.10 + 0.16 * heat) * vec2<f32>(1.0, -1.0);
    let n = normalize(flat + vec3<f32>(waves, 0.0));
    let cold = 1.0 - smoothstep(0.0, 0.25, heat);
    var body = metal(n, oiled(c, n) * mix(1.0, 0.75, cold));
    // Hot in the middle, as if there was light in it
    body += c * heat * 0.32 * (1.0 - clamp(s * s, 0.0, 1.0));
    let rim = smoothstep(0.80, 0.97, s) * smoothstep(0.35, 0.65, mine / max(o.f, 1e-6));
    body = mix(body, vec3<f32>(1.0), rim * 0.6);
    return finish(over(body, a, out));
}
