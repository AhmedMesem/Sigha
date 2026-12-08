// Source of the milestone-1 shaders. Not compiled by the build: the SPIR-V
// next to it (src/vk/triangle.spv) is committed and embedded. Regenerate with
// shaders/regen.sh, which needs a translator that is not part of this tree.
struct Vout {
    @builtin(position) clip: vec4<f32>,
    @location(0) col: vec3<f32>,
};

@vertex
fn vs(@builtin(vertex_index) i: u32) -> Vout {
    var p = array<vec2<f32>, 3>(
        vec2<f32>(0.0, -0.6),
        vec2<f32>(0.6, 0.6),
        vec2<f32>(-0.6, 0.6),
    );
    var c = array<vec3<f32>, 3>(
        vec3<f32>(1.0, 0.2, 0.2),
        vec3<f32>(0.2, 1.0, 0.2),
        vec3<f32>(0.3, 0.4, 1.0),
    );
    var o: Vout;
    o.clip = vec4<f32>(p[i], 0.0, 1.0);
    o.col = c[i];
    return o;
}

@fragment
fn fs(v: Vout) -> @location(0) vec4<f32> {
    return vec4<f32>(v.col, 1.0);
}
