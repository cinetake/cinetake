struct ExposureSample {
    row0: vec4<f32>,
    row1: vec4<f32>,
    row2: vec4<f32>,
}
@group(0) @binding(0) var picture: texture_2d<f32>;
@group(0) @binding(1) var picture_sampler: sampler;
@group(0) @binding(2) var<uniform> samples: array<ExposureSample, 9>;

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
            sum += textureSampleLevel(picture, picture_sampler, uv, 0.0);
        }
    }
    // The sampled image is already premultiplied. Average RGB and alpha together.
    // All nine weights remain, including samples with singular geometry.
    return sum / 9.0;
}
