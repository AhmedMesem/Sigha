// Copy of the SHADER const in src/wui/gfx.rs (kept byte-identical until the
// wgpu path is deleted). Entry points: vs, fs, fs_pic. SPIR-V: the tree keeps none; the root crate's copy went with the non-code sweep.
struct Uniforms {
    screen: vec4<f32>,
};
@group(0) @binding(0) var<uniform> u: Uniforms;

struct Vin {
    @location(0) pos: vec2<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) col: vec4<f32>,
    @location(3) e0: vec3<f32>,
    @location(4) e1: vec3<f32>,
    @location(5) e2: vec3<f32>,
    @location(6) e3: vec3<f32>,
    @location(7) drawn: vec2<f32>,
};
struct Vout {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) col: vec4<f32>,
    @location(2) @interpolate(flat) e0: vec3<f32>,
    @location(3) @interpolate(flat) e1: vec3<f32>,
    @location(4) @interpolate(flat) e2: vec3<f32>,
    @location(5) @interpolate(flat) e3: vec3<f32>,
};

@vertex
fn vs(v: Vin) -> Vout {
    var o: Vout;
    let ndc = vec2<f32>(
        v.drawn.x / u.screen.x * 2.0 - 1.0,
        1.0 - v.drawn.y / u.screen.y * 2.0,
    );
    o.clip = vec4<f32>(ndc, 0.0, 1.0);
    o.uv = v.uv;
    o.col = v.col;
    o.e0 = v.e0;
    o.e1 = v.e1;
    o.e2 = v.e2;
    o.e3 = v.e3;
    return o;
}

@group(1) @binding(0) var t: texture_2d<f32>;
@group(1) @binding(1) var s: sampler;

// The share of the pixel at `p` that lies inside every edge of the shape, or 1
// where the shape has no edges to give. An edge is (a, b, c) with a*a + b*b = 1
// and the shape on the positive side, so the left-hand side is the distance in
// pixels from `p` to the edge's line. The pixel is the unit square around `p`.
//
// The square is cut by each edge in turn and what survives is measured: the
// area the shape covers, not a guess from which side of the edge the pixel's
// centre fell. The sweep on the host reaches the same area by walking the edge
// across the pixel's sub-scanlines, and the two agree because they are solving
// the same line.
fn pixel_area(e0: vec3<f32>, e1: vec3<f32>, e2: vec3<f32>, e3: vec3<f32>, p: vec2<f32>) -> f32 {
    var e: array<vec3<f32>, 4>;
    e[0] = e0;
    e[1] = e1;
    e[2] = e2;
    e[3] = e3;
    var near = 1.0;
    var far = -1.0;
    for (var k = 0; k < 4; k++) {
        let q = e[k];
        if (q.x == 0.0 && q.y == 0.0) {
            continue;
        }
        let d = q.x * p.x + q.y * p.y + q.z;
        near = min(near, d);
        far = max(far, d);
    }
    // A pixel more than half a diagonal inside every edge is covered whole, and
    // one further out than that is missed whole. Nearly every pixel of a large
    // shape leaves here, which keeps the walk below to the boundary.
    if (near >= 0.7072) {
        return 1.0;
    }
    if (far <= -0.7072) {
        return 0.0;
    }
    var poly: array<vec2<f32>, 8>;
    var n = 4;
    poly[0] = p + vec2<f32>(-0.5, -0.5);
    poly[1] = p + vec2<f32>(0.5, -0.5);
    poly[2] = p + vec2<f32>(0.5, 0.5);
    poly[3] = p + vec2<f32>(-0.5, 0.5);
    for (var k = 0; k < 4; k++) {
        let q = e[k];
        if (q.x == 0.0 && q.y == 0.0) {
            continue;
        }
        var cut: array<vec2<f32>, 8>;
        var m = 0;
        for (var i = 0; i < n; i++) {
            let a = poly[i];
            let b = poly[(i + 1) % n];
            let da = q.x * a.x + q.y * a.y + q.z;
            let db = q.x * b.x + q.y * b.y + q.z;
            if (da >= 0.0) {
                cut[m] = a;
                m = m + 1;
            }
            if ((da >= 0.0) != (db >= 0.0)) {
                cut[m] = mix(a, b, da / (da - db));
                m = m + 1;
            }
        }
        n = m;
        if (n == 0) {
            return 0.0;
        }
        for (var i = 0; i < n; i++) {
            poly[i] = cut[i];
        }
    }
    var twice = 0.0;
    for (var i = 0; i < n; i++) {
        let a = poly[i];
        let b = poly[(i + 1) % n];
        twice = twice + (a.x * b.y - b.x * a.y);
    }
    return clamp(abs(twice) * 0.5, 0.0, 1.0);
}

@fragment
fn fs(v: Vout) -> @location(0) vec4<f32> {
    // the texture is single-channel coverage; tint with the vertex color
    // and premultiply here, so text and rects share one blend state
    let cov = pixel_area(v.e0, v.e1, v.e2, v.e3, v.clip.xy);
    let a = textureSample(t, s, v.uv).r * v.col.a * cov;
    return vec4<f32>(v.col.rgb * a, a);
}

@fragment
fn fs_pic(v: Vout) -> @location(0) vec4<f32> {
    // A picture is its own colour texture: the texel is the pixel and the
    // vertex colour only carries alpha. Same premultiply and blend state as
    // text, so a page raster and a glyph share one frame and one pass.
    let cov = pixel_area(v.e0, v.e1, v.e2, v.e3, v.clip.xy);
    let c = textureSample(t, s, v.uv);
    let a = c.a * v.col.a * cov;
    return vec4<f32>(c.rgb * a, a);
}
