struct ExposureSample {
    row0: vec4<f32>,
    row1: vec4<f32>,
    row2: vec4<f32>,
}
// One picture per sample. A center-only exposure binds the same picture nine times,
// which keeps its arithmetic identical to a single shared texture.
@group(0) @binding(0) var picture0: texture_2d<f32>;
@group(0) @binding(1) var picture_sampler: sampler;
@group(0) @binding(2) var<uniform> samples: array<ExposureSample, 9>;
@group(0) @binding(3) var picture1: texture_2d<f32>;
@group(0) @binding(4) var picture2: texture_2d<f32>;
@group(0) @binding(5) var picture3: texture_2d<f32>;
@group(0) @binding(6) var picture4: texture_2d<f32>;
@group(0) @binding(7) var picture5: texture_2d<f32>;
@group(0) @binding(8) var picture6: texture_2d<f32>;
@group(0) @binding(9) var picture7: texture_2d<f32>;
@group(0) @binding(10) var picture8: texture_2d<f32>;

fn sample_picture(index: u32, uv: vec2<f32>) -> vec4<f32> {
    switch index {
        case 0u: { return textureSampleLevel(picture0, picture_sampler, uv, 0.0); }
        case 1u: { return textureSampleLevel(picture1, picture_sampler, uv, 0.0); }
        case 2u: { return textureSampleLevel(picture2, picture_sampler, uv, 0.0); }
        case 3u: { return textureSampleLevel(picture3, picture_sampler, uv, 0.0); }
        case 4u: { return textureSampleLevel(picture4, picture_sampler, uv, 0.0); }
        case 5u: { return textureSampleLevel(picture5, picture_sampler, uv, 0.0); }
        case 6u: { return textureSampleLevel(picture6, picture_sampler, uv, 0.0); }
        case 7u: { return textureSampleLevel(picture7, picture_sampler, uv, 0.0); }
        default: { return textureSampleLevel(picture8, picture_sampler, uv, 0.0); }
    }
}

@vertex fn vs_main(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let points = array<vec2<f32>, 4>(vec2(-1.0, 1.0), vec2(1.0, 1.0), vec2(-1.0, -1.0), vec2(1.0, -1.0));
    return vec4(points[index], 0.0, 1.0);
}

@fragment fn fs_main(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
    var sum = vec4(0.0);
    let point = vec3(p.xy, 1.0);
    for (var i = 0u; i < 9u; i += 1u) {
        let sample = samples[i];
        if (sample.row2.w == 0.0) { continue; }
        let divisor = dot(sample.row2.xyz, point);
        if (!(abs(divisor) > 1e-8 && abs(divisor) < 1e30)) { continue; }
        let uv = vec2(dot(sample.row0.xyz, point), dot(sample.row1.xyz, point)) / divisor;
        // Out-of-picture space is transparent, not a clamped repeat of edge pixels.
        // NaN/Inf coordinates also fail these finite interval comparisons.
        if (all(uv >= vec2(0.0)) && all(uv <= vec2(1.0))) {
            sum += sample_picture(i, uv);
        }
    }
    // The sampled image is already premultiplied. Average RGB and alpha together.
    // All nine weights remain, including samples with singular geometry.
    return sum / 9.0;
}
