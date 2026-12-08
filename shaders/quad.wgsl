// Stage-2 test shader: position is already NDC, colour passes through.
struct Vin {
    @location(0) pos: vec2<f32>,
    @location(1) col: vec4<f32>,
};
struct Vout {
    @builtin(position) clip: vec4<f32>,
    @location(0) col: vec4<f32>,
};

@vertex
fn vs(v: Vin) -> Vout {
    var o: Vout;
    o.clip = vec4<f32>(v.pos, 0.0, 1.0);
    o.col = v.col;
    return o;
}

@fragment
fn fs(v: Vout) -> @location(0) vec4<f32> {
    return vec4<f32>(v.col.rgb * v.col.a, v.col.a);
}
