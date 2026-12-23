// The liquid wave behind Wavly's full screen player, from MeshBackdrop.tsx of the web version:
// the plane is bent twice, and five colors of the cover roll over it.

struct Wave {
    // width, height, seconds, frame
    v: vec4f,
    c: array<vec4f, 5>,
};
@group(0) @binding(0) var<uniform> W: Wave;

@vertex
fn vs(@builtin(vertex_index) vi: u32) -> @builtin(position) vec4f {
    return vec4f(vec2f(f32((vi << 1u) & 2u), f32(vi & 2u)) * 2.0 - 1.0, 0.0, 1.0);
}

fn hash(p: vec2f) -> f32 {
    var q = fract(p.xyx * 0.1031 + W.v.w * 0.0137);
    q += dot(q, q.yzx + 33.33);
    return fract((q.x + q.y) * q.z);
}

fn linear(c: vec3f) -> vec3f {
    return pow(max(c, vec3f(0.0)), vec3f(2.2));
}

fn bend(p: vec2f, t: f32) -> vec2f {
    var w = p;
    w.x += 0.44 * sin(w.y * 1.55 + t * 0.56) + 0.24 * cos(w.y * 2.85 - t * 0.41);
    w.y += 0.44 * cos(w.x * 1.48 - t * 0.49) + 0.24 * sin(w.x * 2.65 + t * 0.36);
    let f = w;
    w.x += 0.30 * sin(f.y * 2.35 - f.x * 1.15 + t * 0.68);
    w.y += 0.30 * cos(f.x * 2.20 + f.y * 1.25 - t * 0.61);
    return w;
}

@fragment
fn fs(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    let res = W.v.xy;
    let t = W.v.z;
    // WebGL counts rows from the bottom.
    let at = vec2f(pos.x, res.y - pos.y);
    let p = (at - 0.5 * res) / min(res.x, res.y) * 1.32;

    let q = bend(p, t);
    let drift = vec2f(0.38 * sin(t * 0.24), 0.38 * cos(t * 0.20));
    let r = bend(q * 0.78 + drift, t * 0.84 + 4.1);

    let a = 0.5 + 0.5 * sin(q.x * 1.50 + q.y * 1.08 + t * 0.48);
    let b = 0.5 + 0.5 * cos(r.x * 1.82 - r.y * 1.42 - t * 0.42);
    let c = 0.5 + 0.5 * sin((q.x - r.y) * 2.10 + t * 0.58);
    let crest1 = smoothstep(0.24, 0.88, a * 0.62 + c * 0.38);
    let crest2 = smoothstep(0.28, 0.90, b * 0.66 + (1.0 - a) * 0.34);
    let ribbon = pow(smoothstep(0.42, 0.95, 0.5 + 0.5 * sin(q.x * 2.35 + r.y * 1.95 + t * 0.64)), 1.55);

    let c3 = linear(W.c[3].rgb);
    let c4 = linear(W.c[4].rgb);
    var col = linear(W.c[0].rgb);
    col = mix(col, linear(W.c[1].rgb), smoothstep(0.14, 0.86, a));
    col = mix(col, linear(W.c[2].rgb), smoothstep(0.18, 0.88, b) * 0.86);
    col = mix(col, c3, crest1 * 0.82);
    col = mix(col, c4, crest2 * 0.74);
    col = mix(col, mix(c3, c4, c) * 1.38, ribbon * 0.30);

    let v = at / res - 0.5;
    col *= clamp(1.0 - dot(v, v) * 0.54, 0.60, 1.04);
    let grain = (hash(at) + hash(at.yx + 17.0) - 1.0) / 255.0;
    return vec4f(clamp(pow(max(col, vec3f(0.0)), vec3f(1.0 / 2.2)) + grain, vec3f(0.0), vec3f(1.0)), 1.0);
}
