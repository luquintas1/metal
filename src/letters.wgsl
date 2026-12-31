// The letters of "metal.", for the logo (`logo.wgsl`) and for the opening (`intro.wgsl`). A small letter is 1
// tall, and the line is y = 0.

const WIDE: f32 = 0.125; // Half of a stroke
const ROUND: f32 = 0.3; // The corners
const DOT: vec3<f32> = vec3<f32>(7.02, 0.16, 0.0);

fn line(p: vec2<f32>, a: vec2<f32>, b: vec2<f32>) -> f32 {
    let q = p - a;
    let v = b - a;
    return length(q - v * clamp(dot(q, v) / dot(v, v), 0.0, 1.0));
}

// The edge of a box with round corners, from the line up
fn frame(p: vec2<f32>, size: vec2<f32>) -> f32 {
    let q = abs(p - size * 0.5) - size * 0.5 + ROUND;
    return abs(min(max(q.x, q.y), 0.0) + length(max(q, vec2<f32>(0.0))) - ROUND);
}

fn m(p: vec2<f32>) -> f32 {
    var d = line(p, vec2<f32>(0.75, 0.0), vec2<f32>(0.75, 1.0));
    if (p.y > 1.0 - ROUND) { return min(d, frame(p, vec2<f32>(1.5, 1.0))); }
    d = min(d, line(p, vec2<f32>(0.0, 0.0), vec2<f32>(0.0, 1.0 - ROUND)));
    return min(d, line(p, vec2<f32>(1.5, 0.0), vec2<f32>(1.5, 1.0 - ROUND)));
}

// Upside down it is also the a
fn e(p: vec2<f32>) -> f32 {
    let d = min(line(p, vec2<f32>(0.0, 0.5), vec2<f32>(1.0, 0.5)), line(p, vec2<f32>(0.5, 0.0), vec2<f32>(1.0, 0.0)));
    if (p.x > 0.5 && p.y < 0.5) { return d; }
    return min(d, frame(p, vec2<f32>(1.0, 1.0)));
}

// A stem that turns to the right on the line
fn stem(p: vec2<f32>, long: f32) -> f32 {
    let d = min(line(p, vec2<f32>(0.0, ROUND), vec2<f32>(0.0, 1.45)), line(p, vec2<f32>(ROUND, 0.0), vec2<f32>(long, 0.0)));
    if (p.x > ROUND || p.y > ROUND) { return d; }
    return min(d, abs(length(p - vec2<f32>(ROUND)) - ROUND));
}

fn word(p: vec2<f32>) -> f32 {
    var d = min(m(p), e(p - vec2<f32>(2.02, 0.0)));
    d = min(d, min(stem(p - vec2<f32>(3.54, 0.0), 0.5), line(p, vec2<f32>(3.54, 1.0), vec2<f32>(4.04, 1.0))));
    d = min(d, e(vec2<f32>(5.52, 1.0) - p));
    return min(d, stem(p - vec2<f32>(6.04, 0.0), 0.34)) - WIDE;
}
