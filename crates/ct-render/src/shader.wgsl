// Draws one layer: a transformed quad sampling a texture (or a solid color via a 1×1
// white texture and the tint), output with premultiplied alpha.

struct LayerUniforms {
    // a, b, c, d of the affine transform (unit square -> canvas pixels)
    m: vec4<f32>,
    // tx, ty, canvas width, canvas height
    t: vec4<f32>,
    // Homogeneous denominator g*u + h*v + w (identity: 0, 0, 1).
    perspective: vec4<f32>,
    // visible texture rectangle u0, v0, u1, v1
    uv: vec4<f32>,
    // straight-alpha tint; alpha includes the layer opacity
    tint: vec4<f32>,
    // straight color to fade towards (rgb) and the amount (a)
    fade: vec4<f32>,
    // x: 1 when the texture holds premultiplied alpha
    flags: vec4<f32>,
};

@group(0) @binding(0) var<uniform> layer: LayerUniforms;
@group(0) @binding(1) var layer_texture: texture_2d<f32>;
@group(0) @binding(2) var layer_sampler: sampler;

struct VertexOut {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> VertexOut {
    // Triangle strip over the unit square.
    let unit = vec2<f32>(f32(index & 1u), f32(index >> 1u));
    let px = vec2<f32>(
        layer.m.x * unit.x + layer.m.z * unit.y + layer.t.x,
        layer.m.y * unit.x + layer.m.w * unit.y + layer.t.y,
    );
    let w = dot(layer.perspective.xyz, vec3<f32>(unit, 1.0));
    let ndc = vec2<f32>(px.x / layer.t.z * 2.0 - w, w - px.y / layer.t.w * 2.0);
    var out: VertexOut;
    out.position = vec4<f32>(ndc, 0.0, w);
    out.uv = mix(layer.uv.xy, layer.uv.zw, unit);
    return out;
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    var texel = textureSample(layer_texture, layer_sampler, in.uv);
    if (layer.flags.x > 0.5) {
        // Filtering happened on premultiplied values; continue in straight alpha.
        texel = vec4<f32>(texel.rgb / max(texel.a, 1e-4), texel.a);
    }
    var color = texel * layer.tint;
    color = vec4<f32>(mix(color.rgb, layer.fade.rgb, layer.fade.a), color.a);
    return vec4<f32>(color.rgb * color.a, color.a);
}
