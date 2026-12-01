// Region effects: blur (two passes), pixelate, highlight and spotlight; the shadow and
// glow passes of styled layers.
//
// Each draw covers a quad (`m`, `t`) and computes the effect mask from the region's
// inverse transform, so rotated and elliptical regions with soft edges work the same
// way for every effect.
//
// Large blurs run on a copy of their source reduced by box filtering (`fs_reduce`),
// so that no pass samples more than 150 texels on either side: the passes that read
// the blur map target pixels to source texels with `source`.

struct EffectUniforms {
    // quad: a, b, c, d (unit square -> target pixels)
    m: vec4<f32>,
    // quad: tx, ty; target width, height
    t: vec4<f32>,
    perspective: vec4<f32>,
    // region inverse: a, b, c, d (target pixels -> unit square); shadow and glow:
    // the layer's pixel rectangle x0, y0, x1, y1
    inv: vec4<f32>,
    // region inverse: tx, ty; region width, height in pixels
    inv_t: vec4<f32>,
    inv_perspective: vec4<f32>,
    // x: ellipse (1/0), y: feather in pixels, z: opacity
    shape: vec4<f32>,
    // x: amount (blur sigma in source texels, block size, spotlight dim, highlight
    // strength, reduction factor). Shadow: y, z: offset, w: layer opacity. Glow:
    // y: intensity, w: layer opacity.
    params: vec4<f32>,
    // highlight, shadow and glow color
    color: vec4<f32>,
    // blurs: x: source texels per target pixel, y, z: source texture size
    source: vec4<f32>,
    // shadow and glow: inverse transform (target pixels -> unit square) of the opening
    // they leave out: a, b, c, d
    knockout: vec4<f32>,
    // tx, ty; the opening's width and height in pixels (0: none)
    knockout_t: vec4<f32>,
    // Logical grid origin in target pixels; camera pan moves the pixelation cells.
    grid: vec4<f32>,
};

@group(0) @binding(0) var<uniform> fx: EffectUniforms;
@group(0) @binding(1) var source: texture_2d<f32>;
@group(0) @binding(2) var source_sampler: sampler;
// Shadow and glow only: the layer drawn alone at full opacity.
@group(0) @binding(3) var layer_alone: texture_2d<f32>;

@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let unit = vec2<f32>(f32(index & 1u), f32(index >> 1u));
    let px = vec2<f32>(
        fx.m.x * unit.x + fx.m.z * unit.y + fx.t.x,
        fx.m.y * unit.x + fx.m.w * unit.y + fx.t.y,
    );
    let w = dot(fx.perspective.xyz, vec3<f32>(unit, 1.0));
    return vec4<f32>(px.x / fx.t.z * 2.0 - w, w - px.y / fx.t.w * 2.0, 0.0, w);
}

// 0 outside the region, 1 inside, soft in between.
fn region_mask(p: vec2<f32>) -> f32 {
    let local = vec2<f32>(
        fx.inv.x * p.x + fx.inv.z * p.y + fx.inv_t.x,
        fx.inv.y * p.x + fx.inv.w * p.y + fx.inv_t.y,
    ) / dot(fx.inv_perspective.xyz, vec3<f32>(p, 1.0));
    let size = fx.inv_t.zw;
    var inside: f32;
    if (fx.shape.x > 0.5) {
        // Distance to the ellipse: its implicit function divided by the length of the
        // gradient, so that the soft edge is equally wide all around.
        let r = max(size * 0.5, vec2<f32>(1e-3));
        let q = local * size - r;
        let k0 = length(q / r);
        let k1 = length(q / (r * r));
        inside = min(r.x, r.y);
        if (k1 >= 1e-6) {
            inside = k0 * (1.0 - k0) / k1;
        }
    } else {
        let q = local * size;
        inside = min(min(q.x, size.x - q.x), min(q.y, size.y - q.y));
    }
    return clamp((inside + 0.5) / max(fx.shape.y, 1.0), 0.0, 1.0);
}

fn texel_uv(p: vec2<f32>) -> vec2<f32> {
    return p / fx.t.zw;
}

// The source blurred along `direction` at `q` (source texels).
fn gaussian(direction: vec2<f32>, q: vec2<f32>) -> vec4<f32> {
    let sigma = max(fx.params.x, 0.5);
    let taps = i32(min(ceil(sigma * 3.0), 150.0));
    var sum = vec4<f32>(0.0);
    var weights = 0.0;
    for (var i = -taps; i <= taps; i = i + 1) {
        let w = exp(-f32(i * i) / (2.0 * sigma * sigma));
        let uv = (q + direction * f32(i)) / fx.source.yz;
        sum = sum + w * textureSampleLevel(source, source_sampler, uv, 0.0);
        weights = weights + w;
    }
    return sum / weights;
}

// Source texel position of target pixel `p`.
fn source_at(p: vec2<f32>) -> vec2<f32> {
    return p * fx.source.x;
}

// Box filter: the average of the params.x × params.x source texels under each texel
// of the reduced copy.
@fragment
fn fs_reduce(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
    let n = i32(fx.params.x);
    let last = vec2<i32>(textureDimensions(source)) - 1;
    let origin = vec2<i32>(floor(p.xy)) * n;
    var sum = vec4<f32>(0.0);
    for (var y = 0; y < n; y = y + 1) {
        for (var x = 0; x < n; x = x + 1) {
            let at = clamp(origin + vec2<i32>(x, y), vec2<i32>(0), last);
            sum = sum + textureLoad(source, at, 0);
        }
    }
    return sum / f32(n * n);
}

// First blur pass: horizontal, written as is into a scratch texture.
@fragment
fn fs_blur_h(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
    return gaussian(vec2<f32>(1.0, 0.0), source_at(p.xy));
}

// Second blur pass: vertical, blended into the target inside the region.
@fragment
fn fs_blur_v(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
    return gaussian(vec2<f32>(0.0, 1.0), source_at(p.xy)) * region_mask(p.xy) * fx.shape.z;
}

@fragment
fn fs_pixelate(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
    let block = max(fx.params.x, 1.0);
    let origin = floor((p.xy - fx.grid.xy) / block) * block + fx.grid.xy;
    // Average of four samples spread over the block.
    var color = vec4<f32>(0.0);
    for (var i = 0; i < 4; i = i + 1) {
        let offset = vec2<f32>(f32(i & 1) * 0.5 + 0.25, f32(i >> 1u) * 0.5 + 0.25) * block;
        color = color + textureSampleLevel(source, source_sampler, texel_uv(origin + offset), 0.0);
    }
    return color * 0.25 * region_mask(p.xy) * fx.shape.z;
}

// What is below, magnified around the region centre.
@fragment
fn fs_magnify(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
    let center = fx.t.xy + 0.5 * (fx.m.xy + fx.m.zw);
    let zoom = max(fx.params.x, 1.0);
    let sample_at = center + (p.xy - center) / zoom;
    return textureSampleLevel(source, source_sampler, texel_uv(sample_at), 0.0)
        * region_mask(p.xy) * fx.shape.z;
}

// Multiplied with the target (blend state: dst * src).
@fragment
fn fs_highlight(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
    let k = region_mask(p.xy) * fx.params.x * fx.shape.z;
    return vec4<f32>(mix(vec3<f32>(1.0), fx.color.rgb, k), 1.0);
}

// Drawn over the whole target: black outside the region.
@fragment
fn fs_spotlight(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
    let a = (1.0 - region_mask(p.xy)) * fx.params.x * fx.shape.z;
    return vec4<f32>(0.0, 0.0, 0.0, a);
}

// Clears the quad of an offscreen texture (blend state: replace).
@fragment
fn fs_clear() -> @location(0) vec4<f32> {
    return vec4<f32>(0.0);
}

// How much of a shadow or glow to draw at `p` so that, once the layer is drawn over it
// with its opacity (params.w), the two look like one picture drawn with that opacity:
// what the layer covers at full opacity hides the halo at every opacity.
fn underlay_share(p: vec2<f32>) -> f32 {
    let opacity = fx.params.w;
    // At full opacity what covers the halo hides it anyway: the layer itself, or the
    // layer drawn later in place of a stand-in (`underlay_only`), whose halo therefore
    // stays whole under its outline.
    if (opacity >= 1.0) {
        return 1.0;
    }
    var covered = 0.0;
    if (all(p >= fx.inv.xy) && all(p < fx.inv.zw)) {
        covered = textureLoad(layer_alone, vec2<i32>(p), 0).a;
    }
    return opacity * (1.0 - covered) / max(1.0 - covered * opacity, 1e-4);
}

// How much of a shadow or glow is left out at `p`: 1 inside the layer's opening (see
// `knockout`), 0 outside, soft over a pixel.
fn knocked_out(p: vec2<f32>) -> f32 {
    let size = fx.knockout_t.zw;
    if (size.x <= 0.0 || size.y <= 0.0) {
        return 0.0;
    }
    let local = vec2<f32>(
        fx.knockout.x * p.x + fx.knockout.z * p.y + fx.knockout_t.x,
        fx.knockout.y * p.x + fx.knockout.w * p.y + fx.knockout_t.y,
    );
    let q = local * size;
    let inside = min(min(q.x, size.x - q.x), min(q.y, size.y - q.y));
    return clamp(inside + 0.5, 0.0, 1.0);
}

// Drop shadow of a styled layer: its horizontally blurred alpha (the source) blurred
// vertically, moved by params.yz and colored.
@fragment
fn fs_shadow(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
    let blurred = gaussian(vec2<f32>(0.0, 1.0), source_at(p.xy - fx.params.yz)).a;
    let a = blurred * fx.color.a * underlay_share(p.xy) * (1.0 - knocked_out(p.xy));
    return vec4<f32>(fx.color.rgb * a, a);
}

// Glow of a styled layer: like the shadow without offset, strengthened by params.y so
// that the halo is fully colored at the layer's edge.
@fragment
fn fs_glow(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
    let blurred = gaussian(vec2<f32>(0.0, 1.0), source_at(p.xy)).a;
    let share = underlay_share(p.xy) * (1.0 - knocked_out(p.xy));
    let a = clamp(2.0 * blurred * fx.params.y, 0.0, 1.0) * fx.color.a * share;
    return vec4<f32>(fx.color.rgb * a, a);
}
