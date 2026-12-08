// Copy of the SHADER const in src/wui/gfx.rs (kept byte-identical until the
// wgpu path is deleted). Entry points: vs, fs, fs_pic. SPIR-V: src/vk/wui.spv.
struct Uniforms {
    screen: vec4<f32>,
};
@group(0) @binding(0) var<uniform> u: Uniforms;

struct Vin {
    @location(0) pos: vec2<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) col: vec4<f32>,
};
struct Vout {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) col: vec4<f32>,
};

@vertex
fn vs(v: Vin) -> Vout {
    var o: Vout;
    let ndc = vec2<f32>(
        v.pos.x / u.screen.x * 2.0 - 1.0,
        1.0 - v.pos.y / u.screen.y * 2.0,
    );
    o.clip = vec4<f32>(ndc, 0.0, 1.0);
    o.uv = v.uv;
    o.col = v.col;
    return o;
}

@group(1) @binding(0) var t: texture_2d<f32>;
@group(1) @binding(1) var s: sampler;

@fragment
fn fs(v: Vout) -> @location(0) vec4<f32> {
    // the texture is single-channel coverage; tint with the vertex color
    // and premultiply here, so text and rects share one blend state
    let a = textureSample(t, s, v.uv).r * v.col.a;
    return vec4<f32>(v.col.rgb * a, a);
}

@fragment
fn fs_pic(v: Vout) -> @location(0) vec4<f32> {
    // A picture is its own colour texture: the texel is the pixel and the
    // vertex colour only carries alpha. Same premultiply and blend state as
    // text, so a page raster and a glyph share one frame and one pass.
    let c = textureSample(t, s, v.uv);
    let a = c.a * v.col.a;
    return vec4<f32>(c.rgb * a, a);
}
